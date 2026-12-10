# Musicat backend architecture — engineering research and handoff

**Research date:** 2026-12-07 · **Status:** proposal, not an accepted ADR · **Scope:** backend control plane, storage, asynchronous execution, providers, security, deployment and cost. No implementation or repository changes.

## 1. Executive decision

The strongest architectural candidate is a **PostgreSQL-centered modular monolith with separately deployed API and durable worker processes, private object storage and direct authorized media delivery**. This is not a recommendation to preserve any particular framework. It is a recommendation to minimize distributed consistency boundaries while independently scaling the workloads that actually differ: interactive requests, provider I/O, media processing, and delivery of audio bytes.

For a greenfield implementation, Go and Node.js/TypeScript are both credible primary languages. Go + River deserves a first-class evaluation, especially for a long-running backend with bounded concurrency, predictable resource use and deployment simplicity. TypeScript + Graphile Worker (or River's JS implementation if its maturity and transactional semantics check out) is a credible alternative for an API-heavy product. Rust is a strong choice for audio and resource-sensitive processing, but not an automatic choice for the entire backend. An immediate language rewrite is not justified by the evidence; use a controlled comparative benchmark before choosing. Managed Postgres, identity, storage, and realtime can be retained or replaced independently. Edge functions are useful for small, bounded tasks, not a reliable execution substrate for arbitrary-duration jobs.

**Most important invariants:** exact recording identity, authorization at every issuance of media access, durable intent before acknowledging background work, idempotent effects, no silent provider substitution, and no private metadata sent to external services without permission. Do not confuse an available provider with a licensed provider.

| Decision area | Recommended direction | Reconsider when |
|---|---|---|
| Application shape | Modular monolith, explicit modules and API contract; API and worker separate processes | A module has independent ownership, materially different scaling or isolation needs |
| Database | Managed Postgres primary, migrations, connection pooling, PITR | Measured capacity or geographic requirements exceed its practical limits |
| Job execution | Transactional Postgres queue; benchmark River, Graphile Worker and existing queue | Queue write load harms interactive SLOs, or workflows require durable orchestration |
| Media | Private immutable object keys, authorized grants, HTTP range delivery directly or through a secure CDN | Revocation requirements, locality, economics or format delivery change |
| Provider integration | Capability adapters, policy and orchestration separate from clients | Individual adapters warrant process/network isolation |
| Realtime | Best-effort authorized notifications plus durable snapshots/revisions | Session fanout, latency or isolation dictates dedicated gateway |
| Search/cache | Postgres indexes and bounded local caches first | Measured relevance or latency demands dedicated search/cache |
| Deployment | Containers in one region near DB; managed services where economical | RTO, residency, or scale justify multi-region / additional control planes |

### Evidence policy and limitations

- **Verified — code:** implementation observations from actual upstream source files, linked in §3 and §15. **Verified — docs:** documented contracts, limits and licenses, not a benchmark. **Proposed:** Musicat design, settings, thresholds and estimated workloads. **Reported:** supplied Musicat engineering/lyrics notes, not independently verified production state.
- Source review is targeted, not an exhaustive audit: upstream branch URLs were inspected through public web retrieval and are mutable; exact commit SHAs were not captured. No projects were cloned, built, profiled or fault-injected. Before adopting a dependency, pin a release/SHA, inspect its exact migrations, tests, license and security advisories, and repeat failure tests. Source inspection depth differs by project.
- No live Musicat repository audit, database measurements, infrastructure credentials, production traffic, or actual provider contracts were available/used. The project notes report a TypeScript backend, Supabase Auth/Postgres, R2 originals and derivatives, a scheduled Postgres queue, and Desktop/Tauri compatibility; these are inputs, not verified deployments. All traffic forecasts, SLOs and budget assumptions below are proposals, not measured performance or vendor quotes.

## 2. Workload and architecture requirements

Musicat is more than a personal-library file server. It must coordinate shared and private libraries, catalog/provider search, recording-specific playback, upload processing, requests, lyrics enrichment, playlists, history and recommendations, and collaborative sessions. Separate the fast path from potentially unbounded work. Library cardinality (100k–1M recordings) and concurrent listeners are independent scaling dimensions. A million metadata rows does not automatically require sharding; one million FLAC files do have substantial storage cost.

| Path | Nature | Dependency policy |
|---|---|---|
| Sign in, library, playlist, permissions | Short transactional requests | Postgres; bounded pool, no mandatory third-party music provider |
| Resolve playback | Exact asset selection + permission + URL issuance | DB and local signer; no network-wide search to substitute a recording |
| Stream audio | Large byte throughput, seeks and reconnects | Object storage/CDN; no ordinary API process in data path |
| Search | Local index then external discovery | Independent deadlines, partial results and source attribution |
| Upload/ingest | Multi-step, potentially CPU/IO heavy | Durable jobs, staged object storage, resource quotas |
| Lyrics | Cached response then asynchronous improvements | Recording identity, provenance, permission to query/store/display |
| Requests | Durable user intent; owner or authorized automation resolution | DB transaction, job if policy permits, visible status |
| Listening events | Append-heavy, deduplicated | Batch ingestion; rollups async; privacy and deletion support |
| Listen Together | Low-latency control messages, reconnectable state | Session membership, authoritative revisions; independent audio grants |

Non-goals: player decoder choice, exact recording matching algorithms, recommender model selection, full offline replication protocol, and music synchronization algorithm belong to the companion research documents. Define their backend interfaces here. Do not place scraped media acquisition or credential-sharing in the design; provider rights and documented interfaces are prerequisites to any automation.

## 3. Source-level investigation

### 3.1 Supabase Storage — transactional metadata versus object bytes

**Verified — code:** `src/storage/uploader.ts`, `Uploader.authorizeUpload`, `completeUpload` and upload failure handling [S1]. The preflight attempts a permission-scoped create/upsert. The uploader then stores data using a versioned object location. Its completion path opens a privileged transaction with an object lock and explicitly addresses rechecking authorization after metadata may have changed. Failure schedules administrative cleanup of the uploaded version. `src/storage/object.ts` [S2] imports backend abstractions, object cleanup, signed token scopes and database types. The architecture separates the metadata database from blob adapters. The repo documents Fastify/TypeScript, Postgres metadata, RLS, and HTTP/TUS/S3 interfaces [S3].

**Interpretation:** a SQL transaction cannot atomically commit arbitrary S3 effects; a permission probe before writing is not sufficient if access changes during transfer. Borrow the lifecycle of reserve → stage → validate → publish → reconcile. Immutable object versions and cleanup tasks simplify failure handling. Use a short transaction for final publication and a separate garbage collector, not a DB lock during upload. A direct R2 integration is smaller than a general-purpose multi-protocol storage service, but shifts responsibility for ACL, quotas, multipart uploads and repair onto Musicat. Supabase Storage is an alternative, not necessarily a dependency. Its full storage schema is not the Musicat catalog schema.

**License:** Apache-2.0 [S3], review notices and dependencies if reusing code.

### 3.2 Nuclear — capabilities and source pairing

**Verified — code:** `packages/player/src/services/providersHost.ts` [S4] implements `createProvidersHost` with indexes by provider kind and provider ID; kinds include metadata, streaming, discovery, lyrics, dashboard and playlists. Registration can select a default provider; unregistering the active provider picks another of the same kind. Persisted selection is reconciled at bootstrap, including a metadata provider's registered streaming partner. Observers receive updates. Nuclear is a desktop player/plugin architecture, not an authoritative multi-tenant backend.

**Interpretation:** adopt a capability registry, typed inputs and outputs, explicit source pairing and lifecycle. Do not inherit its first-provider fallback as an exact-recording playback policy. A backend needs isolation, credential boundaries, rate limits, account/territory scope, provenance and durable task states that this file does not supply. Provider IDs and recording IDs must be separate.

**License:** AGPL-3.0 [S5]; study architecture and independently design Musicat interfaces; do not transplant code without assessing obligations, including network-use provisions.

### 3.3 Navidrome — thin transport and shared playback core

**Verified — code:** `server/subsonic/stream.go`, `Router.Stream` and `Router.Download` [S6]. Stream obtains the requested media file by ID, calls a transcoding decision resolver with request parameters, constructs a stream, sets response metadata and delegates serving, closing it on completion. Download performs its own enabled-downloads check and dispatches single-file or archive behavior. Both use common transcode and streaming abstractions for single tracks.

**Interpretation:** keep a common playback policy/service across Desktop, legacy API and shared sessions, not three independent implementations. Unlike a local library, Musicat should usually return an authorized asset grant rather than serve or transcode every stream through its Go/TS HTTP server. This inspected route does not establish the entire authorization chain; do not infer that a media lookup alone is secure. Navidrome's local filesystem and single-server deployment assumptions are not evidence of multi-tenant cloud scalability.

**License:** GPL-3.0 [S7]. Architectural reference, not copy/paste code for an incompatible project. Core streamer file lookup attempted at two obsolete/incorrect paths; those files were not verified in this investigation.

### 3.4 Jellyfin — scheduled maintenance versus distributed work

**Verified — code:** `Emby.Server.Implementations/ScheduledTasks/ScheduledTaskWorker.cs` [S8]. A scheduled task object is wrapped with trigger initialization, execution state, progress events, a current Task, and logging; the most recent result is read/written as JSON on local disk, and trigger configuration is also serialized locally. Execution uses a cancellable asynchronous task. This illustrates an administrator-visible maintenance subsystem in a media server.

**Interpretation:** keep named maintenance jobs, history, progress, cancellation and owner-triggered retry in Musicat, but persist per-item work and retries centrally for replicas. A stored last-run result is not a durable distributed queue. The inspected component does not demonstrate a cross-node lease protocol or exactly-once effects. Jellyfin's richer playback/transcode subsystems were not exhaustively reviewed here.

**License:** upstream root GPL-2.0 text [S9]; verify file-level and dependency terms before reuse.

### 3.5 Graphile Worker — Node/TypeScript on Postgres

**Verified — code:** `src/worker.ts`, `makeNewWorker` [S10] accepts claim, completion and failure callbacks, keeps active-job state, invokes task execution and emits lifecycle events; it handles empty/error fetches and polling. **Verified — docs:** SQL-native enqueue, `LISTEN/NOTIFY` wakeups with polling and `SKIP LOCKED` claims, retries, named serial queues and `job_key` [S11–S13]. An already locked job can cause a new job with the same logical key to be queued, depending on mode. Unclean process termination is documented to leave locks for at least four hours under default recovery behavior. That is a potentially serious interactive-job recovery issue, not a benchmark claim. The exact claim SQL migration was not successfully retrieved; claim semantics here are documentation-derived.

**Interpretation:** attractive when TS is the main backend, especially enqueueing inside a business transaction. Do not equate a queue job key with idempotency of an upload or provider result. Verify recovery behavior on the pinned release; a watchdog cannot blindly unlock active workers. If the worker crash-recovery SLA is minutes, require evidence that safe recovery meets it or select another queue. Session-mode connections or dedicated direct connections may be needed for LISTEN; do not assume transaction pooling preserves session state.

**License:** MIT [S11].

### 3.6 River — Go transactional queue and explicit rescue

**Verified — code:** `internal/jobexecutor/job_executor.go` [S14] wraps execution with context cancellation, queue-wait statistics, panic recovery and result reporting through a completer. `internal/maintenance/job_rescuer.go` [S15] runs periodic stuck-job rescue; source defaults shown are one hour before rescue and a 30-second maintenance interval, with configurable rescue duration and retry policy. This is not a proof of short lease expiry or exactly-once execution. **Verified — docs:** `InsertTx` pattern/transactional enqueue, retries, schedules, unique jobs; current upstream advertises compatible Go, JS/TS, Java, Ruby and Rust implementations [S16]. Advanced workflows/global concurrency are advertised as Pro features; check what open-source library actually provides in the pinned version.

**Interpretation:** Go + River is a strong greenfield contender. Benchmark rescue with a duration longer than legitimate job runtime, per-job timeouts and idempotent effects; do not assume a canceled goroutine has ceased external side effects. Polyglot queue claims need compatibility tests across pinned clients, including migrations and unique-key semantics. For TS implementation assess SDK parity before selecting it over Graphile.

**License:** consult River's current [LICENSE](https://github.com/riverqueue/river/blob/master/LICENSE) and separate Pro/SDK terms; exact license classification not confirmed from retrieved excerpt. License verification is an adoption gate, not presumed permissive.

### 3.7 Temporal — durable workflow state, not just a queue

**Verified — code:** `service/history/api/signalworkflow/api.go`, `Invoke` [S17] runs under workflow state update logic, checks duplicate signal request IDs, rejects completed executions, records signal events and requests a workflow task when appropriate. **Verified — architecture:** History persists workflow events, mutable state and internal transfer/timer tasks; Matching partitions task queues for polling workers; transfer tasks bridge persistence and dispatch [S18–S19]. This architecture includes shard ownership/fencing and transactional outbox-style dispatch. Workflow execution resumes via replay; external activities still need safe retry semantics.

**Interpretation:** excellent for branching, multi-day, human-approved imports, compensations and long-running cross-system operations. It adds a workflow control plane, persistence, history retention, worker versioning/determinism discipline and a different failure model. A single lyrics fetch or metadata refresh does not warrant a Temporal cluster. If adoption becomes justified, prefer a managed offering unless operations experience makes self-hosting economical. Never put media blobs or full private lyrics in workflow histories; use references. A DB transaction and Temporal start are not atomic: use a transactional outbox with deterministic workflow IDs.

**License:** Temporal server MIT [S20]; SDK/cloud terms separate.

### 3.8 Other candidates and boundaries

- PGMQ: inspected SQL entrypoint [S21]; documented visibility timeout, explicit delete/archive, SQL-only or extension install [S22]. Appropriate when producers and consumers need a language-neutral DB primitive. Requires application-managed retries, job status, deduplication, dead letters, execution concurrency, and operational tools. Visibility-window exclusivity is not end-to-end exactly once.
- Managed SQS: standard delivery may duplicate/reorder; visibility timeout and dead-letter policy [S23–S24]. Decouples queue throughput from Postgres, but needs an outbox to bridge transactional business state. Evaluate as a later alternative, not as an open-source implementation.
- Redis/BullMQ or Valkey-backed execution: useful candidate for independent high-volume work. Requires separate persistence/failover configuration, reliable publishing via outbox, and explicit side-effect deduplication. Not source-audited here. Redis-based cache does not imply Redis should also become the authoritative job store.
- Kafka/Redpanda: event streams with replay/consumer offsets may become attractive for large listen-event pipelines and independent analytics consumers. Not a replacement for a delayed retry job engine. Not source-audited here.
- Fastify (TS), Go net/http/chi, Rust axum/Tokio: plausible HTTP candidates; framework internals not audited here. Benchmark full application endpoints rather than hello-world throughput. OpenTelemetry is the proposed instrumentation standard, not a dependency selected by a completed comparison.

## 4. Architecture alternatives and language decision

Scoring below is a qualitative engineering hypothesis for a small team operating a growing multi-user service. Scores 1–5, higher is better. Weights: correctness/durability 30%, operational simplicity 25%, latency/scaling headroom 20%, development velocity 15%, portability 10%. Scores are not measured and a close result is not meaningful. Both container designs assume the same database, media path and reliability semantics.

| Alternative | Correctness | Ops | Scale | Velocity | Portability | Weighted |
|---|---:|---:|---:|---:|---:|---:|
| Go modular API + River workers | 4 | 4 | 5 | 3 | 5 | 4.15 |
| TS modular API + transactional queue workers | 4 | 4 | 4 | 5 | 4 | 4.15 |
| Rust modular API + durable workers | 4 | 3 | 5 | 2 | 5 | 3.75 |
| Edge-only, durable DB queue + scheduled invocations | 3 | 5 | 3 | 4 | 3 | 3.65 |
| Modular API + Temporal from day one | 5 | 2 | 4 | 3 | 4 | 3.65 |
| Early microservices + external broker | 3 | 1 | 5 | 2 | 4 | 2.85 |

Score sensitivities: existing team fluency may swing velocity by one or two points; a strict recovery target can reduce correctness scores for queues with slow crash recovery; managed Temporal can improve its operational score. Do not use this matrix to justify a rewrite. If no existing implementation were present, choose between Go and TS after a representative spike; if both meet targets, prefer the team that can operate and debug it reliably. Rust's compile-time ownership, async ecosystem and efficient native integration are valuable, but ownership complexity, compile times and hiring/learning costs matter. A native Rust desktop client does not require a Rust backend. Go's goroutines/context and simple distribution work well for provider I/O, but bounded concurrency and SQL transaction discipline still matter. Node/TS has strong ecosystem and shared schemas, but must isolate CPU-heavy code from the event loop; type annotations do not validate runtime data.

### Edge functions vs regional API

Hosted Supabase limits currently list 256 MB memory, 2 seconds CPU per worker, 150/400 seconds wall-clock free/paid, 150 seconds request idle timeout [S25]. These can change. Use edge for signed webhooks, small auth checks, redirects or bounded read paths if measured latency improves. A nearby isolate calling a distant primary DB can cost more round trips than a regional service. `waitUntil`, cron and Realtime notifications are not a job durability guarantee. Do not run arbitrary FFmpeg, large backfills or long session sockets in bounded isolates. Keep scheduling as a trigger to durable storage, not the source of truth.

## 5. Proposed target architecture

```mermaid
flowchart TD
  C[Desktop / legacy Tauri / future clients] --> A[Versioned API: regional modular monolith]
  C --> RT[Authorized realtime transport]
  A --> P[(Postgres: business state + jobs + outbox)]
  A --> I[OIDC / JWT identity]
  A --> G[Media grant signer]
  G --> C
  C --> O[(Private object storage / authorized CDN)]
  P --> W[Provider and maintenance workers]
  P --> M[Isolated media-processing workers]
  W --> X[Approved providers]
  M --> O
  W --> P
  M --> P
  P --> R[Outbox relay / invalidation]
  R --> RT
  A --> T[Telemetry]
  W --> T
  M --> T
```

One codebase/domain model need not mean one OS process. Start with API and worker entrypoints and a separate isolated media worker image when needed. Scale independently using the same durable job store; keep network calls outside database transactions. The API must continue serving cached/local catalog and existing media when a provider is down. Do not route provider calls or playback bytes through Postgres. No Kubernetes, service mesh or multi-region write system by default.

### Domain ownership

| Module | Owns | Exposes |
|---|---|---|
| Identity/access | accounts mapping, library membership, roles, access revisions | principal verification, permission decision |
| Catalog | recording/release/artist relations, aliases, external references | exact lookup, candidate matching |
| Library/media | library entries, asset versions, upload sessions, grants | ingest/finalize, resolve authorized asset |
| Providers | adapters, capability/policy/config, attempts | search, fetch approved metadata, resolve eligible source |
| Requests | request and fulfillment status, owner moderation | create, approve, close, retry |
| Lyrics | candidate versions, credits, verified selection, consent | current read, enqueue enrichment |
| Playlists/social | ordered entries, membership, invitations | revisioned mutations |
| Listening | listen event IDs, privacy flags, rollups | append batch, retrieve stats |
| Sessions | membership, authority, playback revision, queue | snapshot, commands, notification |
| Jobs/operations | job state, attempt metadata, dead letters, maintenance | enqueue, cancel/retry, metrics |

Modules communicate through typed application services; only owners write their tables. Shared transaction across modules is allowed via explicit use-case orchestration, not unrestricted cross-module repository writes. Start with logical schemas or clearly named tables; do not create one database per module. DB-level constraints and RLS enforce invariants; app modules express domain authorization. Generate OpenAPI and clients; runtime request validation and stable version/error schema are mandatory. Do not expose worker administration or raw provider credentials to clients.

## 6. Data model, consistency and APIs (conceptual, not migrations)

- `recording` stable internal identity; `release_track` appearance; `provider_ref` unique provider/namespace/external ID with match status and provenance. `library_entry` belongs to a library and refers to recording or unresolved upload. Keep current upload IDs stable via alias/mapping, not a destructive rewrite.
- `asset` immutable object version with content checksum, codec, duration, sample rate, bytes, ownership and state; independent of release metadata. Do not collapse remaster/live/edit into title-based matching. A content hash proves byte equality, not recording identity; storage dedupe across tenants risks privacy side channels and deletion errors.
- `upload_session` staged key, owner, expected size/checksum, expiry, finalization idempotency key. `asset_variant` keyed by asset/version/encoding profile. `job` carries stable IDs only; `job_effect` or domain unique constraint guards commits. `outbox_event` durable event ID, aggregate ID/revision, type/version, creation time, publish tracking. `provider_attempt` typed outcome and latency, no raw private payload by default.
- `session` has authoritative revision and membership; `listening_event` has client-generated event ID scoped to user, source and recording/asset identity. Retention and account erasure are first-class. Playlist mutation uses expected revision to reject lost updates; offline client sync semantics coordinated with local-first research.

API examples (names proposed, no implementation): `POST /v1/uploads`, `POST /v1/uploads/{id}/finalize`, `POST /v1/media/{id}/grant`, `GET /v1/library?cursor=`, `GET /v1/search`, `POST /v1/requests`, `GET /v1/recordings/{id}/lyrics`, `POST /v1/listens:batch`, `GET /v1/sessions/{id}`, `POST /v1/sessions/{id}/commands`. Mutations return an ID and committed revision, not a promise of successful future effects. `202 Accepted` for accepted pending jobs, `409` stale revision, `429` with retry guidance, sanitized `503` for temporary dependency failure. Unauthorized private ID access can return indistinguishable 404. Retry-safe POSTs use idempotency key bound to principal and request digest; different payload for same key is conflict.

## 7. Durable jobs, workflow semantics and recovery

### 7.1 Queue selection

| Mechanism | Atomic enqueue with domain DB | Execution/recovery | Cost/complexity | Best fit |
|---|---|---|---|---|
| Existing Postgres queue | Possible; verify actual implementation | Unknown beyond supplied local lyrics prototype lease test | Low extra infra, high bespoke correctness burden | Retain only if fault tests pass |
| Graphile Worker | Yes via DB function | retries, named queues; documented long unclean-crash lock | DB + Node process | TS tasks where recovery SLO fits |
| River | Yes with same DB transaction | retries, uniqueness, configurable rescue; verify deadlines | DB + worker; SDK/Pro evaluation | Go worker or tested compatible SDK |
| PGMQ | Yes via SQL | visibility/redelivery; app supplies richer lifecycle | DB only plus consumer | language-neutral primitive |
| SQS / external broker | No; use outbox | visibility/redelivery, DLQ | per-request charge and integration | queue isolation and heavy bursts |
| Temporal | No; use outbox or explicit reconciliation | persisted history, signals, timers, replay | control plane, history, versioning | durable multi-step business workflows |

Postgres queue advantage: write business intent and enqueue in the **same commit**. If publishing to external broker, write outbox in that commit and relay with retries; consumers deduplicate by event ID. LISTEN/NOTIFY, webhook or Realtime messages are wakeups only. A worker must claim a persisted row even after all notifications are lost. Queue polling, maintenance and vacuum need load budgets. Dedicated worker role and connections; no public queue APIs.

### 7.2 Conceptual lifecycle

`queued → running → succeeded | retry_wait | failed_terminal | canceled`, with explicit attempts, available time, deadline, stable job/effect identity, optional lease owner, expiry and fencing generation when using custom leases. For library queues use supported claim/recovery semantics; do not modify vendor-private tables casually. Job payload holds ID, operation and schema version, not secrets/files. Use short claim transactions (`SKIP LOCKED` or vendor equivalent); never keep a lock open across network I/O. On shutdown stop claiming, drain within a deadline, cancel external calls and allow safe retry. A lease is not proof that a stale worker is dead: conditional publish by expected generation/revision prevents stale overwrites. Object writes should be versioned; external mutations need their own idempotency contract or compensation/reconciliation.

Suggested *starting* policy for custom short work: 60-second lease, renew every 15 seconds, deadline below lease recovery window or renewal while genuinely progressing; adapt per task after tests. For third-party I/O, capped exponential backoff with jitter, respect Retry-After, max attempts and maximum age; differentiate permanent invalid/not permitted from transient unavailable. Job retries after a provider miss should follow expiry policy rather than immediate loops. Terminal failures are inspectable and owner-retryable without duplicating domain effects. Queue starvation protection: reserve capacity for interactive lyrics and upload finalize; bulk imports and analysis cannot consume all slots. Per-provider and per-tenant quotas must be global if workers are replicated, not per-process assumptions.

### 7.3 Failure matrix

| Failure point | Expected behavior |
|---|---|
| API crashes before commit | No acknowledged intent; client safely retries |
| API crashes after commit before response | Idempotency key returns original outcome |
| Worker crashes after claim | Rescue/redelivery after configured bound; no lost work |
| Worker writes object then crashes before metadata | Staged orphan; retry checks version/checksum; GC after grace period |
| DB commit succeeds before ack | Replayed job sees committed effect; no duplicate domain mutation |
| Old worker resumes after rescue | Revision/fence rejects publish; staged version later GC'd |
| Provider times out after processing | Ambiguous effect; reconcile via provider idempotency/query, do not blindly repeat chargeable mutation |
| Notification lost or out of order | Client reconnect reads authoritative snapshot or revision delta |
| Permission revoked during work | Recheck before external disclosure and final publish; suppress result if unauthorized |
| DB outage | No false acknowledgement; existing valid media grants may continue; bounded retry/jitter |

Queue guarantees do not imply end-to-end exactly once. Achieve effectively-once **domain commits** using unique constraints and transactions; some remote effects remain at-least-once or ambiguous. Record this explicitly.

## 8. Media and storage lifecycle

1. Authorized client reserves an upload session with quota and immutable staging key; short-lived multipart/PUT grant restricted to that key, content rules and size as supported. Do not let a client choose final keys or ACLs.
2. Client uploads directly, then finalize submits session ID. Server verifies actual object existence/length and trusted checksum where supported; ETag is not a universal content hash. A worker streams/validates audio, extracts metadata, fingerprints when appropriate, and enforces byte, CPU, memory and duration limits. Untrusted media processing runs sandboxed, no arbitrary network, bounded temp disk, nonroot.
3. Finalize publishes catalog and asset references in a transaction after rechecking permission. Only ready assets are resolvable. Generate derivative versions once when useful; retain originals as policy requires. Deduplicate processing by asset checksum/profile/version within authorized scope.
4. Playback service verifies user/library/asset, codec preference and exact source, then signs a short-lived read grant. Client handles range/206/416, ETag/If-Range, reconnect and refresh of expired grants without switching recordings. Do not proxy bytes through ordinary API. Test range and seeking with actual object store and CDN behavior.
5. Deletion marks access revoked first, then schedules object GC after grace/retention checks. Reconcile missing objects, unpublished staged objects, unfinished multipart uploads and old versions. Never delete referenced content; GC uses a fresh reference check and versioned keys. Backup DB and objects independently, verify checksum and restore consistency.

R2 S3 presigned URLs are bearer capabilities until expiry and cannot be used on custom domains [S26]. They are not a turnkey authenticated CDN cache. If direct origin ranges are satisfactory, use those first. For stronger geographic performance use an authenticated edge gateway/CDN whose token/entitlement check runs *before* cache access, whose origin is private, and whose cache key uses immutable asset/version only after authorization. Do not cache a user-specific signed URL in a shared cache. Revocation is bounded by existing URL TTL; if policy requires immediate revocation, use online gateway checks or tightly short-lived grants with refresh and explicitly accept the remaining already-downloaded bytes. An offline file cannot be retroactively erased by server revocation alone.

## 9. Provider orchestration

Registry by capability (metadata search, recording lookup, stream resolution, lyrics, artwork, enrichment) rather than a single provider interface. Each adapter declares version, capabilities, supported territories/entitlements, credential scope, concurrency limits, attribution and persistence restrictions. Standardized output: provider, external ID, recording match evidence, source version, duration, timestamp, policy/expiry, and typed result (`success`, `not_found`, `rate_limited`, `auth_required`, `forbidden`, `transient_failure`, `invalid_payload`, `ambiguous_match`). Orchestrator selects adapters under legal/access rules, not availability alone.

Interactive search returns local results first, then a bounded parallel fanout for eligible external discovery. Use separate budgets, deadline propagation, concurrency semaphores, cancellation and circuit breakers per provider/capability; avoid retries at every layer. Negative cache genuine misses with short TTL; never convert an outage or 429 into a long-lived miss. Coalesce simultaneous eligible requests using a key incorporating recording, capability, provider/version, language and authorization scope. For workers, durable intent, shared attempts, and final compare-and-set protect owner overrides. Use stale eligible lyrics during a provider outage rather than replacing with wrong-cut matches. Source substitution must be an explicit product choice, not hidden matching by title/artist.

Provider security: allowlisted destinations, SSRF protections including redirect/DNS/IP checks and egress restrictions; never fetch arbitrary client URL; secrets vault, separate identities/scopes, rotation and no client exposure. Honor official API terms, rate limits and access rules; do not bypass provider controls. Private upload metadata requires explicit external lookup consent and minimum necessary disclosure. License to use software does not grant rights to stream/cache/redistribute audio, lyrics, images or provider metadata. Maintain rights matrix per capability, territory and use (display, download, persistence, sharing). Unknown rights = disabled production capability. Owner requests can remain pending or be fulfilled by authorized upload rather than automatically accessing a provider.

## 10. Authorization and privacy

Treat Desktop as untrusted. Authenticate using validated OIDC/JWT (issuer, audience, signature, expiry, rotation); never embed service-role keys. Every user-facing query, media grant, search hit, playlist mutation and realtime channel join must check current authorization. Use principal IDs from validated tokens, not submitted user_id. DB RLS provides defense in depth: app connections use least-privilege role, no broad BYPASSRLS/owner connection; if setting per-request claims use transaction-local values and reset under pooling. SECURITY DEFINER functions narrowly scoped, fixed trusted search_path, explicit grants and cross-tenant tests. Background workers use separate roles and explicit tenant/resource IDs; elevated maintenance paths audited and isolated.

Membership changes increment an access revision and evict relevant cached permission state. Strict revocation operations check current primary state; a stale replica cannot authorize private media. Private/shared library rules, blocked accounts and invite expiration must be tested both for rows and derived artifacts (lyrics, covers, search indexes, recommendation features, realtime events and backup exports). Avoid leaking existence via counts, cache hit timing or error messages. For sessions every participant receives their own authorized media grant; membership in a room alone does not grant rights to the host's private track.

Apply quotas per user/library: concurrent playback grants, upload bytes, queued jobs, bulk search and external requests; enforce abuse controls independent of providers. Encrypt transit and storage, secrets outside repo, log privileged changes, limit access to observability. Account deletion policy includes derived indexes, listen history, backups expiration and retention exceptions. Do not promise deletion from all offline caches. Public deployment requires content rights, notice/takedown process, terms, privacy policy and regional legal review; this is engineering risk, not legal advice.

## 11. Caching, search and realtime

| Layer | Data | Invalidation / caveat |
|---|---|---|
| Desktop | metadata, eligible audio cache, signed URL until expiry | revisions, permission change, local storage policy |
| API process | JWKS, provider descriptors, bounded immutable metadata | TTL + revision; no cross-replica coherence guarantee |
| Postgres | canonical catalog, provider results, search/rollups | transactional writes, provenance/expiry |
| Redis/Valkey (later) | hot shared search or metadata, rate-limit counters | versioned keys, bounded TTL, eviction tolerance; never ACL authority |
| CDN/object | immutable permitted byte variants and artwork | versioned paths; authorization before cache hit |

Avoid stampedes using single-flight/coalescing, TTL jitter and bounded concurrency. No unbounded negative cache. Cache key includes visibility/tenant scope when required; private results never become globally reusable. Authorization changes must not rely solely on eventual invalidation. Start catalog search with indexed normalized fields, trigram and full-text search, keyset pagination, deterministic ordering. Measure relevance and query plans at 100k and 1M records, not just row counts. If adopting Meilisearch/OpenSearch or another index, feed via outbox, enforce visibility at query and recheck before access; rebuild from canonical DB. Keep local-first sync delta/tombstones separate from volatile search caches.

Realtime: private membership-authorized channels; durable revisioned session state in DB or later a dedicated fenced authority; notifications contain minimal IDs/revisions. On reconnect request snapshot then apply newer commands/updates. Avoid writing high-frequency clock ticks to Postgres; publish transport-level sync events with bounded cadence. Compare existing managed realtime vs dedicated regional WebSocket gateway using fanout, reconnection, cross-region latency, revocation and cost. Broadcast/Presence are not authoritative state; LISTEN/NOTIFY is not a durable log. Use outbox for business events that must be observed eventually, not for every ephemeral ping. Companion Listen Together design owns clock correction.

## 12. Capacity and cost model

All examples use decimal GB/TB, illustrative assumptions; not traffic forecasts. Assume 15 MB average original track, 5 MB derivative, 20 MB total; covers/backups excluded. Average streamed bitrate 900 kbps lossless or 256 kbps compressed. One hour = bitrate × 3600 / 8; about 0.405 GB or 0.1152 GB respectively. Peak = illustrative 10% of DAU listening concurrently; 2 listening hours/day/user, 30 days; 4-minute average track, two origin GETs/play as a sizing assumption (ranges, preloads, retries may increase it).

| Scenario | Friends | Growing | Large |
|---|---:|---:|---:|
| Daily active users | 50 | 1,000 | 10,000 |
| Peak concurrent | 5 | 100 | 1,000 |
| Catalog tracks | 100,000 | 500,000 | 1,000,000 |
| Stored audio | 2 TB | 10 TB | 20 TB |
| Monthly listening hours | 3,000 | 60,000 | 600,000 |
| Lossless bytes/month | 1.215 TB | 24.3 TB | 243 TB |
| Lossless peak audio rate | 4.5 Mbps | 90 Mbps | 900 Mbps |
| Compressed bytes/month | 345.6 GB | 6.912 TB | 69.12 TB |
| Plays/month | 45,000 | 900,000 | 9,000,000 |
| Origin GETs/month, no cache | 90,000 | 1.8M | 18M |

At the checked R2 Standard list price ($0.015/GB-month, $4.50/million Class A, $0.36/million Class B, internet egress listed free; free tiers apply) [S27], audio storage before free allowances is about $30/$150/$300 monthly. At 18M Class B GETs, gross read cost $6.48; with 10M included and no other reads, $2.88. Not a total bill: multipart PUTs, HEADs, covers, Worker/CDN processing, backups, compute, provider fees and licenses may dominate. For comparison, a hypothetical alternative at $0.023/GB-month plus $0.08/GB egress would charge ~$460 storage + $19,440 lossless egress for the large scenario before caching/discounts. These are assumed generic unit prices, not a specific vendor quote. If large average track size is 40 MB including variants, storage doubles. If CDN hit ratio is 80%, origin read volume may fall but CDN traffic and cost must still be modeled. Egress-free pricing does not remove copyright, delivery latency or service limits.

Planning budget (USD/month, illustrative assumptions not current quotations):

| Component | Friends | Growing | Large |
|---|---:|---:|---:|
| Managed DB/Auth/realtime baseline | 25–60 | 75–300 | 300–2,000 |
| API containers / ingress | 10–40 | 40–150 | 150–800 |
| General + media workers | 10–60 | 50–250 | 200–2,000 |
| Audio storage, above assumptions | 30 | 150 | 300 |
| Monitoring, backups, extra traffic/ops | 10–40 | 40–150 | 150–1,000 |
| **Subtotal** | **85–230** | **355–1,000** | **1,100–6,100** |

Not included: engineering labor, commercial music rights/provider fees, taxes, enterprise contracts, separately billed CDN egress beyond the assumed direct R2 model, and major one-time imports. Actual managed plan cost and free quotas need current quotes before procurement. Catalog size drives storage even with few listeners. Human on-call burden should be counted: one extra service requiring 2 hours/month at hypothetical $50/hour adds $100/month in opportunity cost.

Worker sizing: arrival λ jobs/s, mean service time S seconds, concurrency c; ideal utilization ρ=λS/c. At 1,000 lyrics jobs/hour and 12s per lookup (illustrative from reported prototype range), λ≈0.278, λS≈3.33 concurrent jobs; at target 70% utilization need 5 slots, **only if provider quota permits**. At 10k imports with 3 CPU-s each, 30k CPU-s = 8.33 CPU-hours, not counting I/O. Backfill drain time ≈ backlog / (service rate − arrival rate); no finite drain when arrivals exceed capacity. Benchmark real distributions, peak rates, quotas and per-job temp disk; do not infer p99 from mean.

Scale decisions should use DB CPU/IO, lock wait, query p95, WAL growth, dead tuples/autovacuum, pool waits, worker queue age and actual origin range bandwidth. Partition listening/event history only when data/retention/query plans justify; use read replicas for non-security reads if primary saturation is proven. Keep media object delivery separate so high audio bitrate does not force a database or API scale-up.

## 13. Reliability, observability and deployment

### Proposed SLOs (validate with product/operations)

| Signal | Initial target / measurement |
|---|---|
| API availability | 99.9% successful eligible first-party requests/month; exclude client errors, track dependencies separately |
| Media grant | p95 <150 ms server-side in primary region on warm DB; record end-to-end separately |
| First local search results | p95 <250 ms server-side at 1M tracks under representative ACL filters |
| Background job start | p95 <5s interactive queue, <60s standard queue while capacity available |
| Short-job crash recovery | within 2 minutes for approved short tasks; queue choice must demonstrate safe behavior |
| Asset correctness | zero known wrong-recording substitutions or unauthorized grants; release-blocking invariant |
| Playback | client startup and rebuffering metrics by region/codec/cache; provisional p95 startup <2s warm network, validate separately |
| Backup/restore | DB RPO ≤15 min, RTO ≤4h initially; separately define object RPO/RTO and demonstrate combined restore |

No SLO is currently measured. 99.9% over a 30-day month allows ~43.2 minutes of unavailability. Provider failures must not be hidden by redefining success: track local search versus external completeness, cached lyrics versus new lookup, and client playback versus grant availability separately.

Instrument API→DB→outbox→worker→provider with trace IDs and job correlation. Structured logs: operation, sanitized error class, provider kind, attempt count, recording/asset ID only if necessary under policy. Never log JWTs, signed URL query strings, raw lyrics, private track titles, credentials or full request headers. Metrics: RED (rate/errors/duration), DB pool/locks/WAL, queue age by priority, jobs retry/terminal/rescued, stale-publish rejection, provider 429/circuit state, bytes/ranges, reconciliation backlog, membership revocation and denial. Limit metric cardinality (no user/job IDs as labels), sample traces and define retention. Use OpenTelemetry compatible instrumentation, managed or self-hosted backend based on cost; basic alerting before adding a complex monitoring stack.

Deploy regional containers (API and jobs; media sandbox separately). Managed Postgres with automated backups and point-in-time restore, private connections/TLS, role separation, pool sizing and alerts. Use an explicit single migration job; expand/contract schema changes, backwards-compatible task payloads, staggered worker upgrades, client version compatibility and rollback. Graceful termination stops claims before drain; readiness checks depend on necessary DB path, not third-party provider status. Start one or two instances depending on availability target; a single VM is a single failure domain. Two API replicas without resilient database and storage do not provide true HA. CI builds pinned images, runs unit/integration/authorization/fault tests, scans dependencies and signs deployment artifacts where applicable. Infrastructure as code, staging with synthetic/authorized test media, separate secrets and budget alerts. No production changes in this research.

Runbooks: provider outage (open circuit, preserve old eligible results), queue backlog (reserve interactive slots, reduce bulk intake, inspect age), runaway spend (quota/restrict new jobs, never delete originals as first response), DB outage (stop accepting durable writes, fail closed on grants), worker crash (rescue + reconciliation), object loss (restore/check references), key compromise (rotate/revoke and audit), restore drill (verify sampled assets and user ACL before serving). Backup database and object inventory/version manifests together; test restore into isolated environment and do not overwrite production automatically.

## 14. Decision gates and handoff plan (future work only)

### Phase A — inventory, no rewrite

Confirm real repository(s)/branch, current API contracts, RLS policies, queue implementation and deployment, provider permissions, S3 grant TTLs, current library sizes, active users, actual billing and recovery needs. The supplied notes report legacy Desktop/Tauri response compatibility and an unpublished TTML path; preserve both until validation. Record DB query plans and worker recovery behavior. Identify owners of identity, catalog and asset IDs. Write ADRs separately after review.

### Phase B — reproducible comparative experiment

Build equivalent isolated benchmark harnesses only after approval: TS + Graphile (and existing worker), Go + River, optionally Rust + mature queue client. Same DB instance/tier, same region, schema, ACL and job mix; same CPU/memory limit and connection budget. Include current versions pinned by commit and exact licenses. Simulate 100k and 1M metadata rows, mixed reads/search/playlist writes/grants, provider stubs with 100ms–15s responses and rate limits, large upload streams, bulk backfill concurrent with interactive jobs. Use warm-up, repeated trials and p50/p95/p99, throughput, RSS, CPU, DB load, queue age, crash recovery and cost per 1M requests/jobs. Compare real code size, migration/release effort and developer debugging experience. No benchmark result has been fabricated in this report.

Mandatory fault injection: kill worker after claim, after object write, after DB commit but before ack; force lease expiration while old worker continues; duplicate enqueue from 100 concurrent callers; DB failover; provider 429/timeout/auth failure; revoke during upload and while cached; lose realtime messages; test signed URL sharing and expiry; verify wrong recording cannot replace exact asset; malformed audio/oversized job; restore from backups. Use deterministic test fixtures, not live provider load. Validate both legacy and new clients. Recovery thresholds must be met without unsafe forced unlocks.

### Phase C — incremental rollout if accepted

1. Establish versioned domain API and shared authorization/recording resolver around existing state. Keep clients stable; no ID rewrite.
2. Choose queue based on fault tests; make durable enqueue atomic with domain changes. Add dedicated provider/maintenance worker and metrics. Existing short scheduled worker can remain if it demonstrably meets SLOs.
3. Implement staged asset lifecycle/reconciliation and verified signed grant behavior if absent. Isolate media processing, rate-limit bulk work.
4. Provider registry + rights matrix + typed outcomes, cached-first lyrics and asynchronous upgrades, no silent fallback. Expand only approved providers.
5. Add capacity gradually; separate realtime/search/analytics only on measured need. If introducing new queue, stop old claims, drain or migrate pending intents by stable effect IDs, verify counts, switch producers atomically, preserve rollback and do not run duplicate workers indiscriminately.

### Proposed escalation triggers (not measured)

- Split media worker immediately when untrusted/native decoding exists; split provider worker by provider or capability only when independent quotas, security or noisy-neighbor isolation require it.
- Evaluate independent broker when queue churn consumes >20% of DB capacity for sustained periods or interactive DB SLO misses persist after indexing, batching, pruning and pool tuning. Measure causality.
- Evaluate Temporal when several production workflows require durable signals, branching, wait states lasting hours/days, compensation or complex restart logic that current queue makes hard to verify. Compare managed costs and history retention.
- Evaluate distributed cache when repeated safe reads materially dominate DB load and in-process caches cannot meet coherence requirements; evaluate dedicated search on measured relevance/latency gap.
- Add read replicas/partitioning on measured query/write pressure; do not shard catalog by user without proving cross-library sharing and search requirements. Add regions when measured client latency, residency or recovery objectives justify data replication complexity.

### Acceptance checklist for a future ADR

- [ ] Upstream releases/SHAs pinned and licenses, SDK parity, terms and security advisories reviewed.
- [ ] Current Musicat deployment and schemas verified rather than inferred from notes.
- [ ] Queue crash recovery meets per-class SLO with no lost acknowledged intent and no duplicate committed effects.
- [ ] Cross-tenant and revocation tests cover API, object grants, caches, workers, realtime and indexes.
- [ ] Exact-recording playback and owner correction survive provider outages and retry races.
- [ ] Representative load benchmark and monthly cost budget reviewed; no rewrite justified solely by theoretical speed.
- [ ] Backup and restore drill with both DB and audio succeeds; rollback plan exists.
- [ ] Rights/consent matrix approved before provider acquisition, durable storage or sharing.

**Open questions:** actual target DAU and countries, rights model for shared catalog, desired revocation bound and offline policy, database recovery target, operator/team fluency in Go/TS/Rust, acceptable spend, required provider isolation, current queue lease behavior, and whether human approvals or long workflows are common. The architecture recommendation does not require answering them before research, but production decisions do.

## 15. Source ledger

Links are inspected branch-level sources or official documentation, accessed 2026-12-07. Code citations identify actual files and functions; documentation-only claims are labeled above. No exact SHA is asserted. Use source history/permalinks in the eventual ADR. Source URLs are included so reviewers can independently reproduce and extend this investigation.

| Ref | Source | Relevant evidence |
|---|---|---|
| S1 | [Supabase Storage uploader.ts](https://github.com/supabase/storage/blob/master/src/storage/uploader.ts) | authorizeUpload, upload error cleanup, completeUpload object lock/permission probe |
| S2 | [Supabase Storage object.ts](https://github.com/supabase/storage/blob/master/src/storage/object.ts) | object abstractions, signed scopes, cleanup imports |
| S3 | [Supabase Storage repository](https://github.com/supabase/storage), [schema design](https://supabase.com/docs/guides/storage/schema/design) | architecture, RLS, metadata, Apache-2.0 |
| S4 | [Nuclear providersHost.ts](https://github.com/nukeop/nuclear/blob/master/packages/player/src/services/providersHost.ts) | capability registry, active selection, pairing |
| S5 | [Nuclear license](https://github.com/nukeop/nuclear/blob/master/LICENSE) | AGPL-3.0 |
| S6 | [Navidrome stream.go](https://github.com/navidrome/navidrome/blob/master/server/subsonic/stream.go) | stream/download decision and serving delegation |
| S7 | [Navidrome license](https://github.com/navidrome/navidrome/blob/master/LICENSE) | GPL-3.0 |
| S8 | [Jellyfin ScheduledTaskWorker.cs](https://github.com/jellyfin/jellyfin/blob/master/Emby.Server.Implementations/ScheduledTasks/ScheduledTaskWorker.cs) | triggers, progress, result history, execution |
| S9 | [Jellyfin license](https://github.com/jellyfin/jellyfin/blob/master/LICENSE) | GPL text |
| S10 | [Graphile Worker worker.ts](https://github.com/graphile/worker/blob/main/src/worker.ts) | claim/execute/fail/complete callbacks and worker lifecycle |
| S11 | [Graphile Worker introduction](https://worker.graphile.org/docs) | documented queue semantics and MIT |
| S12 | [Graphile Worker job keys](https://worker.graphile.org/docs/job-key) | dedup caveats and running-job behavior |
| S13 | [Graphile Worker error handling](https://worker.graphile.org/docs/error-handling) | unclean termination recovery window |
| S14 | [River job executor](https://github.com/riverqueue/river/blob/master/internal/jobexecutor/job_executor.go) | context, panic handling, result and metrics |
| S15 | [River job rescuer](https://github.com/riverqueue/river/blob/master/internal/maintenance/job_rescuer.go) | rescue defaults and configuration |
| S16 | [River repository](https://github.com/riverqueue/river), [River site](https://riverqueue.com/) | transactional enqueue, SDK claims and Pro features |
| S17 | [Temporal signal API](https://github.com/temporalio/temporal/blob/main/service/history/api/signalworkflow/api.go) | signal dedup and event/state transition |
| S18 | [Temporal History implementation architecture](https://github.com/temporalio/temporal/blob/main/docs/architecture/history-service.md) | state/history/tasks, fencing, transactional dispatch |
| S19 | [Temporal Matching implementation architecture](https://github.com/temporalio/temporal/blob/main/docs/architecture/matching-service.md) | task queue partitions and worker polling |
| S20 | [Temporal license](https://github.com/temporalio/temporal/blob/main/LICENSE) | MIT server |
| S21 | [PGMQ SQL implementation](https://github.com/pgmq/pgmq/blob/main/pgmq-extension/sql/pgmq.sql) | SQL installation and queue implementation entrypoint |
| S22 | [PGMQ repository](https://github.com/pgmq/pgmq) | documented visibility timeout, archive/delete |
| S23 | [SQS standard queues](https://docs.aws.amazon.com/AWSSimpleQueueService/latest/SQSDeveloperGuide/standard-queues.html) | delivery and ordering contract |
| S24 | [SQS visibility timeout](https://docs.aws.amazon.com/AWSSimpleQueueService/latest/SQSDeveloperGuide/sqs-visibility-timeout.html) | redelivery, heartbeat, DLQ guidance |
| S25 | [Supabase Edge limits](https://supabase.com/docs/guides/functions/limits) | CPU, wall clock, memory, idle timeout |
| S26 | [R2 presigned URLs](https://developers.cloudflare.com/r2/api/s3/presigned-urls/) | bearer semantics, custom-domain restriction |
| S27 | [R2 pricing](https://developers.cloudflare.com/r2/pricing/) | Standard storage and request pricing, egress |
| S28 | [Cloudflare cache access controls](https://developers.cloudflare.com/cache/interaction-cloudflare-products/waf-snippets/) | authorization before cache, custom-domain design |

Project context (provided, not external verification): `Musicat-Engineering-Notes.md` (Dec 6, 2026) and `Musicat-Lyrics-Research-and-Handoff.md` (Dec 6, 2026). The latter reports local lease recovery, request coalescing, preservation of manual corrections and a limited lyrics benchmark; these are useful test cases, not production evidence.

**Handoff conclusion:** choose architecture before language, durability before throughput, and independently scale work before independently distributing business state. The immediate outcome of this investigation is a proposal and validation backlog, not permission to migrate or implement.
