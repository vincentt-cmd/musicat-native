# Musicat: Local-first metadata and incremental synchronization

**Engineering research and handoff | 2026-12-07 | Status: proposed, not approved or implemented**  
**Target repository path:** `docs/research/local-first-sync.md`

## 1. Executive decision

Musicat should behave like a local music database that happens to synchronize with a service, rather than a remote website that happens to cache a few responses. Persist a queryable, permission-scoped catalog on the device; render from it immediately; synchronize changes in the background; and keep the server authoritative for shared state, access, recording identity and media entitlement. A local-first UX does not require a decentralized, multi-master database.

**Recommended evaluation order:** (1) PowerSync with a supported native SQLite integration, (2) a narrow purpose-built SQLite projection and cursor protocol, (3) Electric read-side sync with a durable native materializer and application write queue, (4) RxDB with a production storage adapter. Evaluate the first two side by side before committing. PowerSync is the strongest packaged fit on paper, not a verified performance winner. A custom solution becomes preferable if packaging, full-text indexing, permission invalidation, storage overhead or operational cost fail the gates in this document. Do not build a generic database replication engine as a first milestone.

Use independently versioned layers: compact catalog metadata, personal state, shared collection membership, recording-bound lyrics, cached media, and online-only services. One million tracks on the service does not imply one million tracks must be replicated to every device. Support full metadata mirrors for authorized libraries where warranted, and bounded/on-demand catalog segments for the general discovery catalog. Never download all artwork, lyrics or audio as a side effect of metadata sync.

### Evidence conventions

- **[CODE]** Source implementation inspected via public raw GitHub files; line numbers below are one-based approximate ranges on retrieved moving branches. These are static readings, not executed tests.
- **[DOC]** Project documentation, repository README/license metadata, or vendor description; not independently proved by running the implementation.
- **[CONTEXT]** Musicat's supplied engineering and lyrics handoff notes from December 6; reported state, not a new audit of the live repository or deployment.
- **[PROPOSAL]** Musicat design, operating policy, target or example requiring review and measurement. All sections 4–13 are proposals unless explicitly tagged otherwise.
- **[OPEN]** Not established; requires an engineering spike, product decision or legal review.

Sources were inspected on December 7, 2026 using public web retrieval. Source links intentionally identify the inspected files on their branches, not immutable commit hashes. Direct git checkout was unavailable in this environment; no upstream tests or benchmarks were executed. Before dependency adoption, pin a release/commit, repeat the relevant inspection and retain the hashes and test output in the repository. No Musicat repository, production database or application was modified.

## 2. Constraints and scope

[CONTEXT] Musicat's engineering notes describe Desktop as the listener app, with the old Tauri app retained as rollout fallback. The documented baseline uses Supabase Auth/Postgres, permission checks for private tracks, R2 originals/streaming copies/covers, authorized signed playback URLs, and private Realtime session channels. Existing upload IDs must remain stable; exact-recording playback is important. The lyrics handoff describes durable asynchronous retrieval and versioned timed lyrics, while durable third-party lyrics storage/display rights remain unverified. These are integration constraints, not evidence that this particular backend is optimal. Verify live migrations and current Desktop architecture before implementation.

[PROPOSAL] Design for 100k and 1M service tracks, a full authorized 1M-track mirror as a stress case, concurrent users with overlapping but nonidentical libraries, multiple devices per account, account changes, temporary offline use, long-disconnected devices, mass catalog edits, deletion, permission changes and interrupted sync. Separate server catalog cardinality, visible library cardinality, per-device residency and online concurrency in every benchmark. No requirements for peer-to-peer collaboration, arbitrary offline owner edits, or perpetual offline access to revoked music have been established.

Non-goals: replacing identity or media infrastructure merely to adopt a sync vendor; syncing raw secrets or storage credentials; replicating every server table; offline external-provider search; invisible substitution of a different recording; distributed rights enforcement on hostile offline devices; implementation in this research task.

## 3. Source investigation and alternatives

### 3.1 PowerSync — server-authoritative, filtered SQLite replication

**Actual code.** [CODE] The Postgres adapter's [`WalStream.ts`](https://github.com/powersync-ja/powersync-service/blob/main/modules/module-postgres/src/replication/WalStream.ts) (P1) implements source replication and repair. In `snapshotTableInTx` (around lines 634–665), the snapshot uses read-committed isolation rather than requiring one long repeatable-read snapshot. The code captures a WAL position after scanning and requires change-stream catch-up before declaring consistency. The initial snapshot path skips already-completed tables, marks the snapshot with a no-earlier-than LSN, and commits a zero LSN to avoid missing changes on retry (around 560–595). This is a coordinated fuzzy snapshot, not permission to combine arbitrary paginated queries with a current timestamp.

[CODE] At the logical commit path (around 1133–1160), the adapter flushes the accumulated operations, handles required re-snapshots, commits the storage progress, then acknowledges the source LSN. It can group several source transactions in a chunk. Missing TOAST data triggers targeted row repair in `resnapshot` (around 845–878). Slot invalidation and disappearance during snapshot have explicit failure paths (around 475–495). The relevant lesson is durable processing before upstream acknowledgment, plus a recovery path when the replication source can no longer serve its cursor.

[DOC] The service checkpoint design (P2) distinguishes a storage-wide operation position from the source LSN and blocks publication until snapshot/catch-up constraints are met. Client write checkpoints relate accepted writes to later observed server state; that is different from merely receiving a successful HTTP response. PowerSync's documented data path groups authorized records into reusable buckets/streams, persists incremental operation history, and sends selected data to clients. Local SQLite writes are captured into an upload queue; application code supplies the authenticated write endpoint and completes queue entries. Sync permissions are explicit rules/streams, not an automatic inheritance of arbitrary API-level RLS.

[DOC] The JS SDK guide (P3) describes CRUD transactions versus batches, priorities, persistent sync status and current Rust sync implementation. The SQLite core README (P4) documents its extension/schema machinery and explicitly warns that low-level APIs are unstable and SDK-internal. Do not integrate directly with private extension functions just to avoid an SDK. [OPEN] Client queue/core internals were not fully inspected; a native SDK packaging spike and exact bucket-remove/overlap behavior test are mandatory. Historical JS internals are not assumed to describe the current Rust client.

**What to borrow:** checkpoint-gated visibility, reusable permission scopes, durable incremental history, mutation upload/echo separation, repair after missing source data, progress metrics. **Fit:** relational local querying plus offline queue in one product. **Costs:** a sync service, replication slot, extra storage and transport, SDK dependency and platform-specific packaging; evaluate expression restrictions and join fanout. Investigate raw-table support, local-only FTS projections and efficient incremental invalidations without depending on undocumented tables. A million rows inside JSON-backed views may have different storage/index/query costs from native typed tables. Benchmark actual selected SDK configuration. Test rule changes, reconnects and in-flight authorization changes; do not assume the service erases device files or enforces immediate offline revocation.

### 3.2 ElectricSQL — HTTP shapes, current read-path generation

[DOC] Current Electric describes itself as a Postgres read-path sync service (E1), not the older bidirectional SQLite ElectricSQL generation. Shapes are partial replicas delivered via HTTP offsets/handles. Do not conflate older Satellite/CRDT/client APIs with the current service. A shape is a maintained row set, not a permission proof; an authenticated service must constrain the allowed projection and predicate and its cache partitioning.

[CODE] [`shape_log_collector.ex`](https://github.com/electric-sql/electric/blob/main/packages/sync-service/lib/electric/replication/shape_log_collector.ex) (E2, around lines 1–13) describes and implements an indexed transaction-routing process and batches shape registration changes. Its writer-down path (around 587–599) removes an invalid shape when a writer fails before flushing, instead of serving a potentially stale log. Source transactions are evaluated with respect to snapshot visibility; replication and log maintenance need coordinated ordering. A shape handle can cease to be valid.

[CODE] [`shape.ts`](https://github.com/electric-sql/electric/blob/main/packages/typescript-client/src/shape.ts) (E3, around 75–110) materializes rows in a JavaScript `Map`, converts values into arrays for row access and subscribes to the stream. Its documented notification contract in the source holds initial notifications until an up-to-date boundary and resets when refetching. [`client.ts`](https://github.com/electric-sql/electric/blob/main/packages/typescript-client/src/client.ts) (E4, around 1022–1046) resets shape state after HTTP 409 and publishes `must-refetch` before requesting again. Handle rotation is a real protocol event, not a generic transient error.

**Implications:** Do not use the simple in-memory `Shape` class for a million-track native desktop catalog. A supported persistent materializer (or carefully written stream-to-SQLite adapter) must store data and its corresponding checkpoint durably together, handle delete/membership changes, and stage a new generation on refetch. A read stream does not supply a durable application mutation queue, domain-level conflict handling, or entitlement policy. Build or adopt those separately. Independent shapes also need explicit consistency rules for relationships; do not assume one shape's up-to-date message proves all other shapes are consistent at a common transaction.

**What to borrow:** stable authorized subscriptions, log offsets, shape invalidation/reset, HTTP caching for genuinely shared immutable chunks, notification coalescing. **Fit:** excellent for read-heavy shared catalogs and web/native interoperability with a proper materializer. **Costs:** more client integration than a turnkey persistent SQLite engine; private responses and auth-sensitive handles must never be served by a public cache. [OPEN] Evaluate current supported persistent integrations, shape membership changes through joins/subqueries, shape count and retention cost on the pinned release. No assumption that all SQL predicates or arbitrary joins are supported.

### 3.3 RxDB — document replication with explicit fork/master reconciliation

[CODE] [`downstream.ts`](https://github.com/pubkey/rxdb/blob/master/src/replication-protocol/downstream.ts) (R1) combines an initial checkpoint walk and a live change stream. If a resync is interrupted, the task queue drops live events that could advance the cursor past unpulled data (around 98–110). It serializes resync against other tasks and schedules checkpoint writes after document persistence (around 529–538). This is a useful model for treating realtime as an optimization over durable recovery.

[CODE] [`upstream.ts`](https://github.com/pubkey/rxdb/blob/master/src/replication-protocol/upstream.ts) (R2) reads local changes from its upstream cursor and also watches local changes. Initial replication throttles outstanding persistence promises to bound memory (around 135–170). It transmits assumed master state and new state to `masterWrite`, receives conflicting master documents, and does not mark unsent batches as successfully uploaded (around 397–444). [`checkpoint.ts`](https://github.com/pubkey/rxdb/blob/master/src/replication-protocol/checkpoint.ts) (R3) stores separate directional metadata and serializes checkpoint changes; cancellation prevents writing a potentially unpersisted checkpoint. [`default-conflict-handler.ts`](https://github.com/pubkey/rxdb/blob/master/src/replication-protocol/default-conflict-handler.ts) (R4) compares content and defaults to the real master document on conflict. That default can discard offline edits; override for appropriate user operations.

[DOC] The replication documentation (R5) requires stable deterministic checkpoint ordering and replicated deletion markers, and describes pull, push and stream hooks. The common `updatedAt,id` example is only safe if the backend provides a correct ordering/visibility guarantee; ordinary wall-clock columns do not automatically satisfy that condition. [DOC] RxDB's production SQLite storage and several performance/search plugins are commercial; its free SQLite trial is documented as limited to 500 nondeleted documents and lacks indexing (R6/R7). The open-source replication core is separate from these premium plugins.

**What to borrow:** assumed-version writes, durable independent cursors, throttled replay, explicit conflict paths, deterministic checkpoint queries. **Fit:** good for independent document-shaped user objects and offline web clients with supported persistence. **Costs:** application must build authorization-aware pull/push/feed logic; joins and music browsing are naturally relational; document duplication, per-document metadata, JS serialization and query/storage limits must be measured. Do not benchmark the trial SQLite adapter as if it were the production engine. Production native support, license cost and privacy behavior remain gates.

### 3.4 WatermelonDB — relational pull/push without a CDC service

[CODE] [`synchronize.js`](https://github.com/Nozbe/WatermelonDB/blob/master/src/sync/impl/synchronize.js) (W1, around lines 33–127) loads last-pull state, includes schema/migration information in a pull, rejects competing synchronizations before applying results, applies remote changes under a database writer, stores the new pull marker and pushes locally tracked changes. It marks only acknowledged local changes synced. Its special initial-load path is explicitly guarded. [`helpers.js`](https://github.com/Nozbe/WatermelonDB/blob/master/src/sync/impl/helpers.js) (W2) overlays locally changed columns on remote state and preserves local deletions; unchanged synced rows can skip redundant writes. The server still owes the protocol a consistent change set and secure access checks. A writer lock is not itself proof that every multi-step storage action is one crash-atomic SQL transaction.

**What to borrow:** sparse edits, no-op skipping, explicit schema negotiation, serialized synchronizer and differentiated bootstrap. **Fit:** strong protocol reference for a simple application-owned pull/push implementation. **Limitations:** verify desktop adapter support; default column merge is unsuitable for permissions/recording identity and can violate multi-field invariants. It is not a general server-side CDC/authorization engine.

### 3.5 Navidrome — music-specific incremental metadata and derived state

[CODE] [`phase_1_folders.go`](https://github.com/navidrome/navidrome/blob/master/scanner/phase_1_folders.go) (N1, around 350–427) persists folder/tags/artists/albums/tracks through transaction repositories, deliberately leaves artist/album enrichment for later phases, invalidates artwork after track reimport, and marks missing tracks and touches affected albums. [DOC] Its scanner architecture (N2) describes staged scan, missing-file handling, parallel album/playlist refresh and final cleanup. The pattern is valuable for Musicat's enrichment pipeline: update core metadata immediately; invalidate or recompute only dependent materializations; do not make a completed lyrics/artwork job prerequisite for library visibility. Navidrome's server scan is not a secure multi-device database replication protocol. Do not copy scanner file-mtime assumptions to remote change-feed semantics.

### 3.6 Other approaches and decision matrix

[DOC] SQLite supports durable WAL-mode storage, concurrent readers and full-text search (S1/S2). Its WAL checkpoint is a local file maintenance concept, entirely distinct from a replication cursor. SQLite is not inherently a cloud sync engine. A custom projection service can use any transactional relational backend, or CDC adapter; it should not expose raw database replication to untrusted clients. CRDT/event-log approaches (e.g., Automerge/Yjs, CouchDB-style revision trees, LiveStore) are further candidates, **not source-audited here**. CRDTs may fit collaborative ordering/text later, but do not solve permission revocation or server-owned metadata by themselves. Zero/Replicache-style query-driven or optimistic-rebase systems are follow-up candidates, not ranked from verified source in this report.

| Criterion | PowerSync | Electric + persistent adapter | RxDB | Custom typed SQLite projection |
|---|---|---|---|---|
| Persistent relational desktop reads | Packaged SQLite; prove platform support | Adapter required | Document storage; production adapter required | Native SQLite |
| Offline writes | Durable SDK queue; application endpoint | Separate queue | Fork/master protocol | Domain-command outbox |
| Shared catalog fanout | Buckets/streams | Reusable shapes | Backend-dependent | Shared scope log/snapshot |
| Permission changes | Rules/streams plus app purge | Authorized proxy/shape invalidation plus app purge | Backend scope logic plus purge | Explicit access epochs and scope edges |
| Durable checkpoint/recovery | Built-in, inspect selected SDK | Stream offsets; materializer responsibility | Replication metadata; backend ordering | Must implement/test |
| SQL joins and FTS | Check view/raw table approach | Local materializer controls | Additional projections/search | Straightforward typed tables |
| Incremental server maintenance | CDC + service storage | CDC + shape logs | App pull backend | App projection log or CDC |
| Operational burden | Medium | Medium | Medium, backend-dependent | Low infrastructure count, high correctness ownership |
| Principal risk | SDK integration/scale/security semantics | Persistence and write-path engineering | Commercial storage and document model | Subtle snapshot/cursor/revocation bugs |

Qualitative assessment, not a speed test or license recommendation. Permission revocation requires application handling for all four. No weighted numeric ranking is defensible without device and load measurements. WatermelonDB is an implementation reference rather than a finalist given the native desktop requirement.

### 3.7 Licensing and dependency review

[DOC] Repository license metadata for the inspected PowerSync service, JS SDK and SQLite core lists Apache-2.0; Electric and RxDB repositories also list Apache-2.0 (L1–L5). Verify the exact pinned versions and nested dependencies/enterprise modules. RxDB commercial plugins have separate terms. Check WatermelonDB and Navidrome license files at the selected commits before any reuse; do not copy Navidrome code into Musicat by default. SQLite core is public domain per its copyright statement (S3); review extensions, drivers and encryption packages separately. Apache-licensed code still carries applicable notice, attribution and patent/redistribution obligations. Researching an algorithm is not the same as importing its code. No implementation or code copying is authorized by this report.

## 4. Proposed architecture and authority boundaries

```mermaid
flowchart LR
  A[Authoritative catalog and permissions] --> B[Transactional projection or CDC]
  B --> C[Scoped snapshot and delta service]
  C --> D[Device sync worker]
  D --> E[(Persistent local catalog and FTS)]
  E --> F[Desktop screens and player]
  F --> G[(Durable intent outbox)]
  G --> H[Authenticated mutation API]
  H --> A
  A --> I[Entitlement and media resolver]
  I --> J[Object store / media provider]
  J --> K[Bounded local media cache]
  K --> F
```

Use server-authoritative shared state, device-authoritative UI preferences and durable user intents, and a local read model as the only normal source for library views. The UI should not need a remote query for browsing data already synchronized. The server determines visible records and playable assets, validates all writes, and controls grant/revoke. Local DB is not a trusted authorization oracle for network access. Preserve existing identity and media systems if they pass integration tests; their replacement would need its own ADR.

### 4.1 Partitioning by visibility, not just table

| Data domain | Local residency | Authority / sync |
|---|---|---|
| Catalog recording/track/release/artist summaries | Authorized library full or selected segments | Server projection, read-only |
| Library and track visibility | Explicit scope memberships | Server ACL/grants, high priority |
| Likes, personal playlists, recent history | Full small user scope / bounded history | Server validated intents, local optimistic overlay |
| Shared playlists and collaboration | Subscribed collections only | Server ACL, ordered entry mutations |
| Recording identity/provider links | Verified lightweight links relevant to visible tracks | Server; versioned, not client-matched automatically |
| Lyrics/cover detail | On demand, selected offline packs | Server revision/provenance, storage rights checks |
| Audio | Explicit offline downloads + bounded streaming cache | Media entitlement; separate file store |
| Full history/aggregates/recommendations | Summary + paged history; cached recommendations | Server derived; locally queue unsent listens |
| Listen Together/presence | Active session only | Online authoritative ephemeral transport |
| Requests/inbox | Own requests and relevant owner data | Server status; optional offline request intents |
| Preferences/queue position | Device DB | Local unless deliberately synced |

Scope examples: shared library, user-owned collection, playlist, private upload owner scope and account-private preferences. Server may share identical library scope logs across entitled users rather than copy a million rows per user. For overlapping memberships track `(scope_id, entity_kind, entity_id)` locally; a row remains visible if at least one current grant still authorizes that exact projection. If two scopes expose different fields, use separate projections and recompute visible fields; do not merge a private rich projection into a broadly visible summary. Treat a private album name or artwork as potentially identifying metadata. Never leak via joined artists, counts, suggestions, playlist placeholders or deleted-row payloads.

### 4.2 Conceptual data model (not a migration)

| Local relation | Key / important attributes |
|---|---|
| `catalog_track` | stable local integer FTS rowid, unique upload/track ID, recording ID if verified, asset revision, release ID, title, normalized sort keys, duration, revision |
| `recording`, `release`, `artist`, `track_credit` | stable external/internal identity, ordered credits, metadata revision; no dedupe by title alone |
| `scope_grant` | account, scope, grant epoch, permitted projection, offline expiry, status |
| `scope_member` | scope, entity kind, entity ID, membership revision; index reverse entity lookup |
| `sync_state` | scope, generation, protocol/schema version, last durable cursor, completeness, last verified grant |
| `likes`, `playlist`, `playlist_entry` | stable IDs, account/owner, entry ID distinct from track ID, order key, row revision |
| `listen_event` | event UUID, device, recording/upload ID, timestamps, pending status |
| `outbox` | mutation UUID, account/device, command type, expected revision, payload, dependencies, status, retry metadata |
| `media_manifest`, `lyrics_cache`, `art_cache` | identity/revision, entitlement scope, format/provenance, byte size, integrity, state, last access |
| `track_search` | FTS5 derived from visible searchable projection, not authoritative |

Foreign-key constraints and staged transaction grouping must account for partial scopes. A playlist may refer to unavailable tracks; retain only a safe unavailable marker where allowed. Never dereference a missing track by searching for a similar recording. Do not expose raw provider access tokens, server-only notes, object storage secrets, or full signed URLs in replicated catalog rows. Keep API DTOs distinct from source database schema; add projection versions independent of schema migrations.

## 5. Synchronization correctness and protocol

### 5.1 Invariants that every engine must meet

1. A durable cursor means all authorized changes through that boundary are applied locally (including removals). Cursor advancement before persistence is forbidden.
2. Snapshot plus subsequent delta equals the server's authorized projection at the same logical boundary, not merely similar row counts.
3. Duplicate messages and repeated mutation deliveries do not produce duplicate effects. A stale update cannot resurrect a deleted record or an invalid grant.
4. Permissions take precedence over eventual convergence; access and derived data are removed on observed revocation before processing ordinary new data.
5. Every acknowledged offline command is durably accepted or rejected with a recoverable outcome; after a lost response retry is safe. Pending state is not lost during catalog replacement.
6. No global scan/refetch for a normal one-row edit; no client-observed half of an atomic logical change where it violates UI invariants.

### 5.2 Custom baseline (for comparison, not instructions to replace a vendor protocol)

Prefer a transactional projection journal when Musicat owns all relevant writes; choose CDC when arbitrary writers, triggers or external admin tools need coverage. All catalog writers, background enrichment, deletes and ACL edits must emit consistent projection changes. If using an application journal, enforce coverage using database triggers/transactional outbox or a single mandatory mutation boundary. A periodic reconciliation oracle detects omissions but is not a substitute for durability.

**Critical cursor trap:** a plain `BIGSERIAL`, sequence allocation or `updated_at` written in a Postgres transaction is not commit-ordered. Transaction A allocates 100, B allocates 101 and commits, client advances to 101, then A commits and is missed. `(updated_at,id)` only breaks ties; it does not solve late commits or clocks. For a limited custom service, serialize projection sequence allocation per scope by locking a transactional scope-counter row and committing changes with the journal; acquire multiple scope locks in deterministic order. For high fanout, prefer a durable post-commit CDC sequencer with source transaction envelopes and an acknowledgment boundary. Do not use `pg_current_wal_lsn()` from arbitrary business SQL as if it were a commit position. Evaluate contention before selecting a journal design.

Logical protocol contract (names illustrative):

| Operation | Result / obligations |
|---|---|
| `GET /sync/manifest` | Auth-derived scopes, grants/epochs, schema, projection version, permitted offline policy, current snapshot descriptors; authoritative even if data cursor unchanged |
| `GET /sync/snapshot/{id}/chunk/{n}` | Stable snapshot generation, compressed chunk, expected digest/size; access checked on each request; never client-selected arbitrary filters |
| `GET /sync/changes?scope&cursor&limit` | Ordered committed transaction envelopes, next opaque cursor, high-water boundary, generation and epoch, explicit removals; bounded bytes/records |
| `POST /sync/mutations` | Validated commands with per-command result, dedupe and returned revision/echo marker; no unrestricted table updates |
| Live wakeup | Signal available work only; pull/reconcile from durable cursor even when a notification is missed |

Cursor token should bind server dataset generation, authorized scope, protocol/projection version, sequence and retention policy. Authenticate or validate token server-side, reject scope substitution, and do not trust cursor for entitlement. Return explicit reset-required for expired/mismatched generations; distinguish 401 session refresh, 403 revocation and transient failure. Return an advancing safe high-water even when no visible change exists, where protocol supports it; never infer that skipped invisible changes can be replayed into a later expanded permission scope. Expanded scope needs its own baseline.

Change envelope: `scope, epoch, generation, commit_position, transaction_id, ordered operations, next_cursor`. Operation: `entity_kind, entity_id, revision, upsert | delete | remove_membership`, field allowlist, and payload if appropriate. Deletion of a source entity and withdrawal of one membership are distinct. Use monotonically comparable revision within a generation, including tombstones; stale messages from invalid generations are rejected. Transactions that span several scopes must either be delivered as one atomic group when needed, or maintain pending references and document a weaker visibility contract. Large server transactions use segmented staging and a commit marker; never apply a partial segment as a complete transaction.

### 5.3 Bootstrap and interruption recovery

For a custom snapshot, materialize a consistent authorized projection and its cursor from the same MVCC/ordered-journal boundary. Immutable chunks should come from the materialized generation, not separate live paginated queries. Option: export a short-lived repeatable-read snapshot on a worker, spool chunk data, then close the transaction; monitor database vacuum/replication pressure. Alternative: coordinated snapshot + change capture following the proven engine protocol. Do not reinvent fuzzy snapshot logic casually.

1. Open existing local DB; check account/lease, schema compatibility, and integrity; show current authorized usable generation.
2. Fetch manifest and process revocations/epoch changes first. Obtain snapshot descriptor for absent, invalid or expired scope.
3. Download chunks with bounded concurrency and digest/length verification. Stage rows under new generation, persist progress after each durable chunk; allow resume or restart if snapshot expired.
4. Replay all changes strictly after baseline to an agreed high-water; validate foreign dependencies and authorized counts/digest where available. Atomically switch active generation; preserve outbox and other scopes. Never keep stale unauthorized data visible during replacement.
5. Resume deltas. For each bounded transaction group, apply entity, membership, FTS/dirty markers and checkpoint in a single local transaction. Notify UI after commit. On network/process failure retry from last durable cursor; on divergence or reset, replace only affected scope.

For first install with no replica, prioritize own state and recently saved/playable library before background catalog completion; label partially available data and do not report a partial count as the total. If full snapshot is large, stage independent coherent scope partitions with explicit readiness. Vendor checkpoints are not interchangeable with this illustrative protocol; use their supported reset semantics.

### 5.4 Deletes, retention, compaction and repair

Keep server tombstone/removal history at least as long as supported incremental reconnect period (proposed 30 days; adjust from usage and cost). Cursors older than retained floor get a scope resnapshot, never a silent empty change response. Retain dedupe command receipts for at least the maximum retry horizon, or use durable natural idempotency keys for permanent events. Compact operation history only when future resumptions remain valid or reset is explicit. Source WAL retention and client delta retention are independent. Detect slot loss, database restore/reseed and nonmonotonic positions with generation rotation; never reuse old cursors against restored history. Compare sampled/full authorized IDs and revision hashes in maintenance mode; use repair only through the same permissions. Do not retain one permanent checkpoint row per abandoned device forever.

## 6. Offline writes and conflict policy

Use an explicit domain-command outbox even if the chosen SDK offers raw CRUD capture: the adapter must preserve the domain operation and idempotency semantics. With PowerSync, decide whether the SDK CRUD transaction itself is the durable intent or whether a synced command table is appropriate; avoid two independently acknowledged queues. For a custom engine, commit the intent and optimistic state together locally. Separate confirmed server projection from pending overlays so a down-sync cannot accidentally erase pending edits. A local accepted indication means durable locally, not yet saved to the cloud.

Lifecycle: `pending -> uploading -> accepted-awaiting-echo -> confirmed`, or `rejected / conflict / canceled`. Recompute optimistic overlays after authoritative changes, preserve dependencies, and handle a server commit followed by lost HTTP response. Server mutation transaction checks current identity, entitlement, base revision where needed, idempotency key (account/device/mutation ID), and domain constraints; then applies and records outcome atomically. A duplicate with a different payload is invalid. ACK only after durable acceptance. Transient retries use exponential backoff + jitter and network availability signals; permanent errors cannot block unrelated operations forever. A 401 pauses for token refresh; 403 removes/blocks revoked scope and rejects pending writes; 409 returns domain conflict where applicable; 429/5xx retry. Adapt vendor upload acknowledgment to these semantics rather than blindly dropping failed operations. Do not accept a retry from a signed-out account under a different user's token.

| Feature | Domain merge rule | User-visible behavior |
|---|---|---|
| Likes | Set desired boolean, server order for concurrent opposite intents; unique `(user,track)` | Instant optimistic state; reconcile on reconnect |
| Personal playlist entry addition | Unique entry UUID, preserve intentionally repeated tracks; idempotent command | Duplicate network requests not duplicate entries |
| Playlist removal | Remove entry ID; removal wins over reorder of same entry | No resurrection from stale edit |
| Playlist ordering | Send entry ID and neighboring IDs with expected version; server assigns fractional/sparse key, rebalance when needed | Rebase around surviving neighbors or report conflict; deterministic tie-break |
| Playlist name/description | Field-specific expected revision or explicit last accepted edit policy | Conflict surfaced for destructive overwrites |
| Play events | Append immutable event UUID; dedupe server-side | Local history immediate, aggregate pending until accepted |
| Requests | Client-generated request ID if supported; idempotent submission | Pending offline distinct from server-confirmed Requested |
| Metadata edits/merges | Owner-only, server revision and validation | Online only initially; no auto-merge of identity |
| Access grants/revocations | Server only | Never optimistic grant; revocation beats all local edits |
| Lyrics corrections | Server review/owner policy; revision-bound to exact recording | Preserve accepted corrections; conflicts explicit |
| Queue/device settings | Device-owned unless a separate cross-device feature exists | Immediate, no required network |

For playlists, fractional order keys are a proposal, not a source finding. Use stable entry IDs and deterministic `(order_key,entry_id)` order, transactional rebalance, and a versioned command contract. No last-write-wins replacement of a whole playlist. CRDT list ordering is optional only if measured collaboration requirements justify it; permission and tombstone policy stay server-authoritative. For offline listen events capture device timestamps and elapsed playback with plausibility validation; never use untrusted device clock as the canonical commit ordering. Stats may include a separately labeled pending estimate. Exact recording and upload IDs are retained even when the catalog later changes.

## 7. Permission model, revocation and security

### 7.1 Threat model and hard limit

Distinguish protection against ordinary stale client state, account mixups, malicious API requests, stolen local device, compromised renderer, and a determined user who has already extracted decrypted bytes. No sync engine can retract data already copied by a disconnected hostile device. Encryption at rest, a signed offline grant and an expiry policy can improve compliant-client behavior; they do not guarantee remote deletion or DRM. An always-offline device cannot discover a newly revoked permission. If the product demands immediate revocation of a class of content, that class must require an online authorization check before access and cannot promise offline access. Document this tradeoff before friend rollout.

### 7.2 Proposed authorization and revocation flow

- Server issues an authenticated manifest of scopes and grant epochs using current authoritative access rules. A JWT is identity evidence, not proof that every previously granted scope remains authorized. Avoid long-lived authorization based only on stale JWT role claims. Derive scope selection server-side; never accept arbitrary WHERE predicates/table names or a claimed user ID. For managed CDC, replication role is private and minimally scoped; app RLS alone does not secure the sync endpoint.
- Every network request for data, snapshot chunk, mutation, signed media URL or lyric detail verifies current permission. For streams, revalidate at bounded intervals and on revocation; terminate unauthorized streams. Token refresh does not restore a revoked scope. Cache keys include scope/projection/epoch where applicable, and private responses are not shared through an unauthenticated CDN. Use short-lived signed media URLs (proposed 5–15 minutes, tune to playback needs) and acknowledge their residual usability until expiry unless a gateway provides stronger control.
- Grant changes increment a monotonic access epoch per relevant authorization scope/account. A revoke must be visible even if the track itself has no updated metadata. Deliver access control as a prioritized channel plus authoritative manifest refresh on startup/reconnect, focus and periodically online. Serialize grant update with local access state. Cancel in-flight fetches; each apply checks account, generation and epoch again. Reject stale responses from before revoke even if they arrive after purge. If refresh is not yet confirmed after reconnect, suspend access to sensitive scopes rather than briefly exposing them.
- On observed revocation first block queries/player and hide UI; transactionally invalidate scope and delete memberships, remove rows no longer visible through another permitted scope, recompute derived summaries/search, remove private lyrics/art manifests and pending unauthorized intents. Then cancel downloads, stop playback where required, purge file cache entries and retries. Use persisted pending-purge markers to finish after crashes. Recheck on next startup; fail closed until it is safe. Do not rely on plain DELETE to physically erase data from SQLite free pages/WAL/backups. Use per-account encrypted data stores where required, secure deletion/checkpoint/compaction as appropriate, OS keychain keys and cryptographic key destruction on logout for isolated files; disclose backup and OS-level limitations. Avoid shared private blobs or use separately revocable account/scope encryption keys and careful reference accounting.
- On grant expansion bootstrap the newly visible scope from its own snapshot/cursor; never assume a prior cursor has all historically omitted rows. If a row remains visible under another grant, retain only that grant's allowed projection. A global delete removes all applicable memberships. A revoked playlist may keep only a user-safe unavailable placeholder if policy permits it; it must not display a private title via a stale history/index/cache.

### 7.3 Offline access policy (product decisions required)

| Class | Proposed default | Expiry behavior |
|---|---|---|
| Public/non-sensitive metadata, if caching permitted | Persistent cached copy | Mark stale; refresh when online |
| Shared friend-library metadata | Signed offline grant, proposed 24h grace | Hide or lock scope when lease expires until verified |
| Private/restricted track metadata and media | Online-only by default; explicit offline policy if approved | Fail closed on expiration, no fallback to stale cached audio |
| Owner's own content | Longer offline allowance only if owner policy permits | Account-local keys and explicit renewal policy |
| Third-party provider metadata/lyrics/audio | Respect provider contract; default no persistent restricted payload | Expire/purge per contract |

The durations above are suggestions, not agreed product requirements. A signed lease should bind account/device, scope, epoch, projection and not-after; use trusted time where feasible, detect clock rollback, and fail closed if validity cannot be established for restricted content. OS clocks and local key stores do not make an untrusted machine tamper-proof. Do not store renewable privileged credentials in the renderer. Account switch: cancel old requests, stop player, clear in-memory views, close old DB, destroy or lock old keys per policy, open only the new account's directory. Keep unsent user intents isolated; never silently upload them under the next account. Logout may require explicit warning about pending offline edits before deleting local state.

### 7.4 Security acceptance gates

Unauthorized records must never appear in network payload, SQL query result, FTS suggestions, counts, cached files, logs, error messages or UI after observed revocation. Test shared row in two libraries; different field permissions on same ID; revoke during snapshot chunk, during delta, during download, during queued write, during active playback, while disconnected and on reconnect; delayed old response after regrant with new epoch; account swap with queued writes; expired token + valid offline grant; expired grant with clock rollback. Test direct endpoint access with another user's scope/cursor, stale CDN data, and SQL/projection injection. For a cooperative connected client, proposed online revoke propagation target p95 under 5 s plus no unauthorized new server response after permission commit (already issued signed URLs explicitly excepted). Measure separately server cutoff, client hide and physical cache purge completion. If offline audio revocation is unacceptable, exclude that data class from offline storage.

## 8. Persistent cache and playback design

Metadata replica is durable product state; it is not an ordinary LRU cache. Evict entire optional coherent scopes with their cursor/readiness, never randomly delete replicated rows while keeping an advanced cursor. User intents and explicit downloads are not disposable. Use per-account paths, one dedicated DB writer, short readers and bounded caches. A renderer restart must not erase catalog state. A first-run offline user without prior authorization has no catalog to show.

### 8.1 Cache policy by class

| Class | Key | Invalidation / persistence |
|---|---|---|
| Track metadata | Track ID + revision + projection scope | Incremental feed and membership removal; no per-start refetch |
| Recording-bound lyrics | Recording/upload ID + timing revision + format/provenance | Revision/identity changes; positive and negative caching separate; only if rights permit |
| Artwork | Content digest or versioned asset ID + size variant + authorized scope | Revision swap, disk LRU, no startup prefetch of all covers |
| Audio | Exact upload/provider asset ID + asset revision + codec/quality + scope | Verified manifest, explicit downloads separate from LRU, revocation overrides pin |
| Provider search | Normalized query + provider + territory/account policy + result version | Short TTL, bounded size, no assumption result identity or availability is permanent |
| Recommendation snapshot | Account + model revision + generated timestamp | Stale display allowed within policy; refresh async |
| Signed URLs | Asset ID + grant epoch + expiry | Memory or short-lived encrypted transient state only, reauthorize on expiry |

Suggested initial budgets: metadata mirror soft budget 2 GB for full large desktop mode; artwork 512 MB; opportunistic audio 2 GB; user-controlled offline downloads separate. These are starting parameters, not guarantees or universal disk limits. Reserve enough disk for a replacement generation, WAL, index build and temp files before downloading; provide a compact mode and pause optional sync under disk pressure. Use actual free-space checks. Media downloads write `.part` files, verify expected size/hash or trusted range integrity, fsync/rename atomically, then publish ready manifest; on crash reconcile orphaned files and partial state. Resume with asset version checks and validated ranges; never append bytes from a different recording revision. Do not include large media bytes in SQLite hot-path rows. Use an LRU index and coalesce duplicate requests for same authorized asset; negative cache genuine misses briefly, do not cache outages as permanent misses. Redact private metadata and provider payloads in telemetry. Avoid storing unlicensed third-party audio or lyrics.

### 8.2 Exact-recording playback and lyrics

Local queue/playlist item references the exact asset or explicitly verified recording relation, not title+artist. Prefer locally authorized complete file, otherwise obtain online signed URL for selected recording, otherwise indicate unavailable. Do not silently switch to a YouTube edit, remaster or live cut. Offline lyrics lookup uses recording-bound cached data; only show line/word/syllable timings for the matched recording and version. Lyrics worker updates should increment revision in the compact metadata feed or detail manifest; actual TTML fetched on demand subject to rights. Enrichment should never block initial album browse. Invalidate audio on asset revision change, lyrics on recording/timing revision, artwork on art digest change; metadata typo should not invalidate immutable media bytes. For offline playback with restricted grants, verify lease locally on start/resume and during playback according to agreed policy.

### 8.3 Feature availability contract

| Feature | Offline after initial permitted sync | Online recovery |
|---|---|---|
| Startup/Home | Local recent items, playlists, cached recommendations | Refresh in background; no blocking network splash |
| Library/search | Local indexed visible catalog, clearly indicate partial coverage | Remote/external results stream independently |
| Playback | Cached complete authorized exact recordings only | Resolve signed URL; resume range if valid |
| Lyrics | Cached authorized version only | Fetch or enqueue missing detail |
| Likes/playlists | Optimistic durable writes where permitted | Replay/rebase with rejection handling |
| History/statistics | Recent local events + cached aggregates | Idempotent ingestion and recompute |
| Recommendations | Last snapshot / local deterministic fallback | Server refreshed; label stale |
| Listen Together | Not live offline; show disconnected, preserve local queue if appropriate | Rejoin with fresh membership and authoritative session clock/asset ID |
| Owner operations/invites | No privilege changes, no invitation redemption offline | Server validation |
| Requests | Optional queue; label Pending sync | Only mark Requested after DB-confirmed acceptance |

## 9. Scale engineering: 100k–1M tracks

### 9.1 Illustrative capacity model

Use decimal MB/GB below. No Musicat production corpus or measured engine result is available; sample real DTOs and database files before approval. Assume an average compact track projection of 300–600 bytes on wire before compression (includes amortized relationship summaries, not lyrics/art/audio); assume 0.6–1.5 KB on disk per track including related catalog rows and ordinary indexes; FTS, sync bookkeeping and temporary space are additional. Compression ratio 2.5:1 is an assumption; actual compression varies. Do not use this model for vendor billing quotes.

| Item | 100k tracks | 1M tracks |
|---|---:|---:|
| Raw compact snapshot | 30–60 MB | 300–600 MB |
| Compressed at 2.5:1 | 12–24 MB | 120–240 MB |
| Base local catalog + relational indexes | 60–150 MB | 0.6–1.5 GB |
| FTS extra at assumed 100–300 bytes/track | 10–30 MB | 100–300 MB |
| Total before sync metadata/WAL/temp | 70–180 MB | 0.7–1.8 GB |
| Full replacement disk headroom, roughly 2x base+FTS | 140–360 MB | 1.4–3.6 GB |
| All audio, at assumed 30 MB/track | 3 TB | 30 TB |

At 25 Mbps effective payload throughput, 120–240 MB requires roughly 38–77 seconds of transfer alone; parsing, disk, index work, latency and overhead increase that. A previously synced launch must not wait for this. At 1M tracks, a 0.5% daily change rate means 5k updates/day. Assuming 600 bytes per change envelope gives 3 MB/day uncompressed shared-scope delta before protocol overhead, or about 1.2 MB with assumed compression. A thousand clients consuming that full delta imply about 1.2 GB/day payload egress; 1k new full installs at 120–240 MB each imply 120–240 GB. Server operation log may be shared by scope; client delivery still costs per client. Private per-user fanout can multiply storage and processing: avoid one million materialized track copies per user when scope grants can share the same projection. Measure multi-scope memberships separately: 1M tracks in 5 overlapping libraries is potentially 5M membership edges even if metadata rows deduplicate.

### 9.2 SQLite query design

Use native typed relational tables where the chosen adapter permits, stable integer local surrogate for FTS rowid and UUID/external stable IDs for synchronization. Never persist or render a million-row JS object list. Virtualized lists with keyset pagination (`sort_key, track_id`), deterministic null/collation rules and indexed bounded queries. For album detail index `(release_id, disc_no, track_no, track_id)`; library membership index `(scope_id, entity_kind, entity_id)` and reverse; likes `(user_id,track_id)`; history `(user_id, played_at, event_id)`; playlists `(playlist_id, order_key, entry_id)`; title/artist browse by normalized sort key + ID. Design indexes from actual `EXPLAIN QUERY PLAN` for real queries; avoid indiscriminately indexing every field. Scope-aware search must join only authorized projections or use a separately derived visible FTS table. Never return stale unauthorized text via FTS snippets. FTS5 external-content tables require explicit consistent maintenance (S1); use triggers or transactional projector and incremental updates, stable rowids, integrity checks and safe rebuilds. Bulk initial loading can build index once on staged generation; don't rebuild FTS after each change. For vendor-controlled schema, test supported hooks/raw tables rather than mutating internal views.

Normalize Unicode deliberately (case/diacritics, transliterations/aliases where appropriate); maintain display text separately, support exact/prefix/artist/album terms, rank locally with deterministic tie-break. Trigram/fuzzy search only after measuring space and latency; remote query handles wider discovery. Incremental derived counts update touched artist/release only, with a periodic repair job. Use materialized UI summaries where indexed aggregates are still expensive. No `SELECT *` over catalog IPC; return projected pages of 50–100 rows, cancellation and debounce (e.g., 100 ms) for rapid search input. Invalidate query families by affected IDs/tables, coalesce notifications by commit or brief frame interval; don't re-run all screens per delta row.

### 9.3 Startup and scheduling

Warm start critical path: identify local account and evaluate offline policy, open persisted DB, perform minimal version check, query first Home/library page, render. Then start network auth/manifest verification, revocation processing, outbox and deltas on background worker. No synchronous remote bootstrap, vacuum, full FTS rebuild, million-row hydration, artwork scan or provider lookup. First run shows onboarding/partial data and resumable progress; distinguish no results from not-yet-synced. Native desktop implementation should own DB and media file handles outside the UI hot path; expose small typed paging/search commands and change notifications. Do not assume which desktop framework is currently deployed; confirm the native app's packaging/runtime. For old Tauri fallback, use compatible server projections and separately versioned cache, not a shared writable file across incompatible engines.

Set one writer per account DB and bounded read pool. WAL mode helps concurrent reads/writes (S2) but long readers delay checkpoints; monitor file size and writer wait. Use short transactions, bounded batch by bytes/time (starting 500–2,000 rows or 1–4 MB, 10–50 ms local writer target, tune), avoid blocking playback UI. Critical ACL transactions take priority; big source transactions stage to disk and activate atomically. Maintain backpressure from DB to download stream. Schedule incremental merges, optimize/vacuum only during idle/power/disk windows; never vacuum every launch. Ensure durability settings match requirement for crash/power-loss behavior (especially outbox); benchmark SQLite synchronous mode rather than silently weakening it. Migration uses additive compatible changes first, version negotiation, staged rebuild when necessary, recoverable backup and preserves pending commands. Do not automatically delete DB on schema/open error; quarantine corrupted replica and recover outbox separately where feasible.

### 9.4 Server scaling and operational control

Separate ingestion/enrichment from projection and sync delivery. Keep shared scope logs/cache artifacts keyed by projection version, avoid per-user materialization for uniform public/shared fields; apply account grants in authorization layer. Batch album imports and metadata correction notifications; avoid unnecessary revision changes for identical payloads. Retain bounded delta history and reusable compressed snapshots; snapshot cache immutable but authenticated private delivery. Use a connection pool, isolate snapshot workload, cap concurrent builds, enforce per-user/device request rate, fair scheduling and adaptive retries. Monitor CDC lag, source WAL retained bytes, disk and replication slot health, scope fanout, log compaction, oldest retained cursor, reset rate, snapshot age, API error rate/egress, mutation age/rejection and client apply lag. A stalled slot can exhaust source storage; alert and define reset runbook rather than allow unbounded retention. Use replica/read scaling only with consistent snapshot-cursor guarantees. Failover must preserve or rotate source generation; verify recovery against authorization and outbox oracle. Test high scope cardinality (many private playlists) independently of track cardinality.

## 10. Validation and benchmark plan (not executed)

### 10.1 Shared workload / environment

Run same sanitized synthetic or licensed real metadata fixture on each finalist. Include 100k and 1M tracks, non-ASCII titles, multi-artist credits, duplicate titles and distinct editions, dense large albums, playlists with repeated entries, overlapping grants, and 0/1/10% private tracks. Test narrow user visibility (1k), medium (100k) and complete (1M) independently; 1, 10, 100 and 1,000 simulated concurrent devices with churn and same shared scopes. Distinguish physical host, OS, CPU, RAM, SSD and engine version. Target Windows/macOS packaged builds and Linux if supported; low-tier 4-core/8 GB laptop and typical 16 GB desktop as proposed test profiles. Record cold OS cache vs warm process restart; online 25 Mbps/80 ms RTT and degraded 1 Mbps/300 ms RTT with loss; airplane mode. Compare compression, payload schema and authorization model apples-to-apples. Do not compare vendor marketing numbers to local prototype numbers. Collect p50/p95/p99, worst-case, RSS peaks, DB/WAL/FTS sizes, server CPU/RAM/disk, egress and correctness hashes. Repeat runs at least 20 times for latency smoke metrics; use hundreds/thousands of operations for meaningful tail distributions; report sample counts.

| Metric | Proposed acceptance target (reference laptop, warm replica unless noted) |
|---|---|
| Launch to usable Home | p95 <= 1 s offline/online, no network dependence |
| Launch to first library page | p95 <= 1.5 s with full 1M mirror |
| Local page/query | p95 <= 50 ms DB, <= 150 ms end-to-end |
| Local search first page | p95 <= 100 ms DB, <= 250 ms end-to-end for ordinary terms |
| Optimistic like/playlist edit | p95 <= 100 ms to durable local state + UI |
| Normal connected delta visibility | p95 <= 2 s after server commit, report separate source/transport/apply lag |
| Observed permission revocation | p95 <= 5 s online client hide; zero post-revoke stale apply |
| One-row change | O(changed rows + affected memberships/indexes), no full catalog scan/refetch |
| Full 1M bootstrap | Resumable, bounded memory; initial usable subset p95 <= 10 s at specified 25 Mbps, complete target <= 3 min (validate) |
| Sync incremental memory overhead | <= 256 MB above idle on reference laptop; report total RSS separately |
| 5k delta replay | <= 10 s local apply on reference SSD, no UI stall > 100 ms attributable to sync |
| Lost response / kill/restart | Zero lost accepted mutations, duplicate effects or skipped durable deltas |
| Permission isolation | Zero unauthorized row/field/media disclosures under test threat model |

These are design budgets, not measured performance. Initial subset target assumes prioritized authorized data of modest size. If full mirror disk exceeds policy, change projection or default residency; do not hide the cost. For a vendor, capture paid-service/hosting model at scale, storage amplification, snapshot and delta egress, support terms and operational staffing.

### 10.2 Correctness oracle and adversarial tests

Maintain a reference server projection at a recorded logical boundary and compare local visible IDs, values, memberships, FTS query visibility and count; compare exact event/mutation IDs and versions. Generate randomized sequences of insert/update/delete/grant/revoke, offline edits, reordering and retries. Assert convergence after each completed synchronization and security after each observed invalidation, not merely at end. Use deterministic random seeds and preserve minimal failing sequence.

| Scenario | Required assertion |
|---|---|
| Initial snapshot while concurrent inserts/updates/deletes commit | No gap, stale overwrite or resurrection at common boundary |
| Late commit after higher allocated sequence | Cursor protocol does not skip earlier allocation |
| Kill after chunk downloaded / mid-apply / after commit before ack | Resume correctly; never durable cursor ahead of rows |
| Duplicate/out-of-order delta, interrupted live feed | Exactly-once effect via revision/idempotency, gap detection |
| Cursor older than retention or source slot lost | Explicit scope reset, outbox retained, no false up-to-date |
| Restore server backup with lower positions | Generation mismatch detected; rebootstrap safely |
| Two offline devices like/unlike and edit same playlist | Documented merge result, no lost unrelated edits |
| Mutation committed but response lost; partial batch failure | Same outcome on retry, permanent error isolated |
| Owner merges/deletes recording or changes asset revision | Stable references/redirect policy; exact asset not silently replaced |
| Revoke in-flight and regrant | Old epoch cannot restore row; only new authorized generation |
| Two accounts same device and stale callbacks | No cross-account reads/writes/keys/files |
| Disk full, DB corrupt, migration interrupted | No premature cursor; playable allowed cache if safe; recovery without deleting pending writes |
| FTS rebuild interrupted / WAL checkpoint blocked | Derived state correct or explicitly unavailable; bounded maintenance recovery |
| Clock rollback/expired grant/disconnected device | Restricted data fails closed under specified offline policy |
| Playback during massive sync | No sync-driven underruns or UI freeze; signed URL and file revision correct |

Fault inject after every durable boundary, including auth fetch, ACL commit, mutation receipt, file rename, snapshot pointer swap and purge marker. Check revoked contents in application-visible SQL/FTS and file manifests; separately document forensic erasure limitations. Include automated contract tests against each SDK version and integration tests with real database transactions, not only mocked events. Track permission and consistency failures as release blockers regardless of speed.

## 11. Implementation handoff and phased gates

**Phase 0 — repository audit and decisions.** Inspect actual Desktop data access layer, local DB/caching implementation, media resolver, current auth and RLS/migrations, playlists/likes/requests/stats/lyrics APIs and all server writers. Verify old Tauri compatibility. Record source commit hashes, table/cardinality statistics and actual launch/search/network waterfall. Agree offline rights/grace and whether full mirror is opt-in/default. Obtain production source adapter privileges and licensing assessment before experiments. No production changes.

**Phase 1 — isolated comparative spikes.** Use disposable backend and synthetic fixture; compare PowerSync native integration against custom native typed SQLite projection + narrowly scoped pull. Test Electric persistent adapter if PowerSync fails or if read-heavy use makes split attractive; evaluate RxDB only with appropriate production storage/license. Build only evaluation prototypes after approval. Pin dependencies; capture binaries/platform support, source links, benchmark logs, server resources and failure matrix. Prove snapshot correctness, authorization and deletion, then performance. Choose via ADR, not by which prototype was quickest to write.

**Phase 2 — read-only shadow replica.** After ADR, add versioned projection for authorized metadata, device DB and isolated cache, snapshot/cursor health metrics. Keep existing read path behind a feature flag; compare oracle counts/IDs/sample fields and no-leak tests. No optimistic mutation yet. Ensure startup offline and account switching safe. Exit only on full security/correctness gates and 100k/1M performance reports.

**Phase 3 — local-first library UI.** Switch library/home/search to local paging, integrate FTS and lazy detail caches. Remote discovery remains separate. Preserve old client APIs. Verify exact-recording playback and no new network calls on ordinary offline navigation. Rollback switches reads back without deleting pending user state. Ship only after packaged builds pass.

**Phase 4 — offline mutations.** Likes, personal playlists, append-only listens, optional requests; domain-command semantics and echo reconciliation. Shared playlists after concurrent edit tests. Add user-visible pending/rejected state and recovery. Privileged mutations remain online. No silent loss on update or rollback.

**Phase 5 — authorized offline media and advanced scopes.** Explicit downloads, cache limits, leases and revocation, per-account encryption review; lyrics/art rights, asset version correctness, shared scope fanout and load/chaos tests. Listen Together remains online. Gradual rollout to test accounts, then friends only with security signoff and operational runbook. Preserve old client behavior and rollback path.

### 11.1 Deliverables for the next engineer

- ADR choosing engine, exact version, native adapter, license, data model and tradeoffs, with rejected candidates and measured evidence.
- Threat model + permission matrix + offline policy approved by product owner; test oracle including overlapping scopes and account switches.
- Versioned catalog projection and mutation API contract, cursor lifecycle and reset/retention semantics, migration plan; no production changes before review.
- Benchmark harness, fixture generator, raw results, query plans, disk sizes, startup traces and fault injection results; no private metadata or secrets committed.
- Runbook: slot lag, service outage, expired cursor, permission incident, cache purge, DB corruption, backup restore/generation change, rollback/upgrade, metrics and alert thresholds.

## 12. Decisions and open questions

| Topic | Proposed default | Required verification / decision |
|---|---|---|
| Sync architecture | Server-authoritative local-first | Approve after comparative spike |
| Device storage | Native SQLite, indexed relational projection | Confirm native app runtime and SDK compatibility |
| Backend | Keep existing authority if compatible; protocol not tied to Supabase | Audit permissions, all writers and replication privileges |
| Catalog scope | Full authorized personal/shared library where useful, subset global catalog | Product defines offline catalog coverage and disk budgets |
| Engine | PowerSync first candidate, custom baseline | Pinned version, raw table/FTS, native packaging, costs and revocation tests |
| Cursor/retention | Durable committed cursor, 30-day delta baseline | Define maximum supported offline/retry period and reset costs |
| Offline permissions | Restricted online-only; explicit signed grant for shareable content | Owner approval, rights and threat model |
| Conflict policy | Per domain, not generic LWW/CRDT | Shared playlist UX and request acceptance semantics |
| File cache | Separate authorized media/art/lyrics, explicit pins | Storage budget, provider rights, encryption/expiry |
| Performance | Targets in section 10 | Actual benchmark evidence required |

Unverified items: actual current Musicat source schema and native runtime, live deployment state, production corpus and concurrency profile, exact engine release hashes and upstream test results, PowerSync current native SDK/SQLite core queue and bucket-removal internals, Electric durable local adapter and current advanced shape semantics, RxDB premium implementation (not publicly audited), direct source audit of other optional candidates, and third-party storage/distribution rights. No numerical capacity or latency claim in this document should be described as measured. The comparison is deliberately biased toward the product's requirements (relational music catalog, shared permissions, offline local reads), not a particular backend vendor. A different backend or engine can win if it meets the same contracts better.

## 13. Source register

Links below are repository-ready references; moving branch links must be converted to pinned commit permalinks at the implementation decision. [CODE] marks files actually read; [DOC] marks supporting material. Not every file in the repositories was inspected.

**PowerSync**

- P1 [CODE] [Postgres WAL replication implementation](https://github.com/powersync-ja/powersync-service/blob/main/modules/module-postgres/src/replication/WalStream.ts): snapshot/catch-up, slot lifecycle, repair, commit and acknowledgment.
- P2 [DOC] [Service checkpoint design](https://github.com/powersync-ja/powersync-service/blob/main/docs/replication/06-checkpoints.md): storage/source positions and write checkpoints.
- P3 [DOC] [JS SDK engineering guide](https://github.com/powersync-ja/agent-skills/blob/main/skills/powersync/references/sdks/powersync-js.md): upload queue, schema, priorities and SDK generation. See also [architecture overview](https://powersync.com/sync-postgres).
- P4 [DOC] [SQLite core README](https://github.com/powersync-ja/powersync-sqlite-core): SDK-only extension interfaces and build notes.

**Electric**

- E1 [DOC] [Electric repository / read-path architecture](https://github.com/electric-sql/electric), [HTTP contract](https://github.com/electric-sql/electric/blob/main/website/electric-api.yaml).
- E2 [CODE] [Shape log collector](https://github.com/electric-sql/electric/blob/main/packages/sync-service/lib/electric/replication/shape_log_collector.ex): shape indexing/registration, failed writers.
- E3 [CODE] [Shape materialization](https://github.com/electric-sql/electric/blob/main/packages/typescript-client/src/shape.ts): in-memory Map and notification boundaries.
- E4 [CODE] [Shape stream client](https://github.com/electric-sql/electric/blob/main/packages/typescript-client/src/client.ts): HTTP 409, invalid handles, refetch.

**RxDB**

- R1 [CODE] [Downstream replication](https://github.com/pubkey/rxdb/blob/master/src/replication-protocol/downstream.ts): resync and stream ordering.
- R2 [CODE] [Upstream replication](https://github.com/pubkey/rxdb/blob/master/src/replication-protocol/upstream.ts): change checkpoints, throttling and conflict response.
- R3 [CODE] [Checkpoint persistence](https://github.com/pubkey/rxdb/blob/master/src/replication-protocol/checkpoint.ts): directional metadata and serialization.
- R4 [CODE] [Default conflict handler](https://github.com/pubkey/rxdb/blob/master/src/replication-protocol/default-conflict-handler.ts): server-state resolution.
- R5 [DOC] [Replication protocol](https://github.com/pubkey/rxdb/blob/master/docs-src/docs/replication.md): pull/push/stream requirements, deletion markers.
- R6 [DOC] [SQLite adapter trial vs production](https://rxdb.info/rx-storage-sqlite.html).
- R7 [DOC] [Commercial plugin tiers](https://rxdb.info/premium/).

**Additional references**

- W1 [CODE] [WatermelonDB synchronization orchestrator](https://github.com/Nozbe/WatermelonDB/blob/master/src/sync/impl/synchronize.js).
- W2 [CODE] [WatermelonDB conflict helpers](https://github.com/Nozbe/WatermelonDB/blob/master/src/sync/impl/helpers.js).
- N1 [CODE] [Navidrome scan/import phase](https://github.com/navidrome/navidrome/blob/master/scanner/phase_1_folders.go).
- N2 [DOC] [Navidrome scanner architecture](https://github.com/navidrome/navidrome/tree/master/scanner).
- S1 [DOC] [SQLite FTS5](https://www.sqlite.org/fts5.html), especially external-content consistency and merges.
- S2 [DOC] [SQLite WAL mode](https://sqlite.org/wal.html), checkpoint behavior and reader constraints.
- S3 [DOC, follow-up license reference] [SQLite copyright](https://sqlite.org/copyright.html).
- L1–L5 [DOC] Repository license metadata: [PowerSync service](https://github.com/powersync-ja/powersync-service), [PowerSync JS](https://github.com/powersync-ja/powersync-js), [PowerSync SQLite core](https://github.com/powersync-ja/powersync-sqlite-core), [Electric](https://github.com/electric-sql/electric), [RxDB](https://github.com/pubkey/rxdb).
- [CONTEXT] Musicat Engineering Notes and Musicat Lyrics Research and Handoff, December 6, 2026, supplied to this project. Do not commit private operational details or credentials from these notes.

**Final recommendation:** commit this as research only, after review. Approve an isolated two-finalist evaluation, not a production migration. Optimize Musicat around persistent authorized metadata, incremental correctness and exact recording availability; treat instant startup and offline access as explicit, tested product contracts.
