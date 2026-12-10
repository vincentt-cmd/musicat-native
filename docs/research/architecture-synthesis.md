# Musicat — Architecture synthesis and implementation direction

December 7, 2026 | Proposed umbrella architecture; not an accepted ADR or implementation authorization.
Suggested repository path: `docs/research/architecture-synthesis.md`.

## 1. Executive decision

Build Musicat as a server-authoritative, local-first streaming platform with a provider-neutral recording catalog, a modular backend, durable asynchronous processing and direct authorized media delivery. Keep the native client and existing transactional infrastructure where they meet the requirements; change the responsibility boundaries rather than rewrite everything. Optimize for 100k catalog tracks and stress test 1M; distinguish service catalog, visible library, device residency and concurrent users. These are planning scenarios, not forecasts.

The strongest conclusions are architectural invariants, not specific library selections. Adopt stable exact asset references, persistent scoped local metadata, versioned contracts, independent provider outcomes and durable idempotent work. Retain PostgreSQL, Supabase Auth and R2 provisionally. Evaluate Go versus TypeScript only for workloads that need a long-running backend. The ongoing search bake-off must decide retrieval technology, not this synthesis.

## 2. Evidence and limitations

Inputs: six full reports dated December 7 (recording identity, local-first sync, backend architecture, recommendations, Listen Together, audio playback), earlier Unified Search, engineering notes and lyrics handoff, and the user's reported benchmark/product audit checkpoints. The six reports contain targeted static upstream source readings and documentation; they do not supply commit-pinned runtime reproduction or actual Musicat performance measurements. Source links and upstream licenses need review at adoption. This synthesis is not an independent re-audit of upstream code or Musicat's current branches. The audio-playback architecture report is now included; native decoder and device API selection remains subject to comparative testing. The user asked to disregard a later old-prompt lyrics report, so it is excluded.

Reported early search data at 10k: A0 NDCG@10 0.297, A0d 0.802, A1 0.917 (p95 0.75 ms), Meilisearch 0.923, Typesense 0.917. These are partial default runs, not a winner. The automatically generated labels share typo/version/normalization assumptions with A1 and some other engines. Tuned runs, independent human labels and lifecycle tests are still necessary. Reported current catalog 340 tracks/4 accounts is a baseline, not an architecture ceiling. Product audit findings are reported code inspection, not independently reproduced.

## 3. Decision register

| Area | Disposition | Gate |
|---|---|---|
| Rust/Sonora client | Retain provisionally | Package, test product parity; do not claim speed superiority without comparison |
| PostgreSQL | Retain as authority | Access, consistency, backup and representative load tests |
| Supabase Auth | Retain | JWT validation, role and revocation tests |
| R2 | Retain | Immutable asset versions, range recovery, entitlement and restore tests |
| Modular domain backend | Adopt direction | Additive API boundaries; no wholesale rewrite |
| Go vs TypeScript | Prototype if migration is justified | Same workload, DB, worker recovery, maintenance and cost |
| Dedicated workers | Adopt direction | Existing queue fault tests; compare River/Graphile/PGMQ as needed |
| Persistent SQLite read model | Adopt direction | Native packaging, resource and security gates |
| PowerSync vs custom sync | Prototype | Snapshot/cursor correctness, revocation, native FTS, startup, incremental cost |
| Internal search engine | Pending | Frozen benchmark and supplementary validation |
| External search | Adopt progressive source sections | Sonora integration and federated failure tests |
| Recording identity | Adopt conceptual boundaries | Additive schema review, reversible mapping evidence |
| Chromaprint | Prototype | Authorized audio, alignment and precision tests |
| MusicBrainz | Selectively adopt core metadata | Provenance, field rights, mapping coverage |
| Recommender | Adopt metadata/seed-first hybrid direction | Audible event data, eligibility, manual evaluation |
| Public listening graph | Prototype | Licensed aggregate data, mapping coverage and uplift |
| Audio embeddings / ALS / LightFM | Defer | Rights, meaningful data, held-out improvement |
| Listen Together | Adopt server-authoritative timeline direction | Player presentation-clock capability and transport tests |
| Supabase Realtime vs WebSockets | Prototype before change | Revocation, latency, reconnect, operational cost |
| Temporal, Redis, ANN service, sharding | Defer | Demonstrated bottleneck or workflow need |
| Kubernetes, early microservices, graph DB | Reject for now | Revisit only for concrete requirements |

## 4. Shared architecture and contracts

```mermaid
flowchart LR
  UI[Native UI and player] --> L[(Scoped SQLite catalog)]
  UI --> API[Versioned modular API]
  API --> DB[(Postgres authority + jobs + outbox)]
  DB --> SY[Snapshot and delta delivery]
  SY --> L
  DB --> W[Durable provider and processing workers]
  W --> P[Approved external providers]
  W --> R[(Private immutable media objects)]
  API --> G[Authorized exact asset grant]
  G --> UI
  R -->|Direct range delivery| UI
  API --> RT[Authorized room event transport]
  RT --> UI
```

- Catalog owns recording identities, versions, provider mappings and evidence. Library/media owns existing upload IDs, immutable asset references, availability and grants. No matching in ordinary playback resolution.
- Authorization owns current scope and permission generations. Every server read/command/grant checks its relevant policy. Local caches and search indexes are derived state, not access authorities.
- Sync owns authorized projections, durable checkpoints, removal events and local application. Search consumes this projection, not a second independent catalog. Index rebuilding and incremental updates must be coherent with visibility.
- Provider capabilities are explicit (search, metadata, playback, lyrics, recommendations), with stable source IDs, deadlines, typed failures and policy/rights. Reuse Sonora's existing traits; avoid an unrelated registry in every subsystem. Client versus server adapter placement depends on credential/privacy/latency requirements.
- Jobs own durable intents, attempt/retry policy and idempotent domain commits. Use wakeups only as optimization. Never hold a transaction during remote calls. Use an outbox or equivalent for replayable committed changes. Share logical semantics across modules, not necessarily the same high-volume physical event table.
- Player owns exact source selection, actual audible position/duration, buffering and device capabilities. Sessions own shared timeline; listening owns immutable observations; recommendations consume derived features. Lyrics own recording/version-bound payload and timing provenance.

Minimal shared contracts to design before new feature-specific migrations: `PlayableRef` (stable upload/provider reference, immutable asset revision where known, optional version); `CatalogProjection` (authorized metadata plus scope/revision); `ProviderOutcome` (success/miss/transient/rate limit/denied/ambiguous/etc.); `ListenEvent` (event ID, actual asset and recording if known, audible duration, context, termination); revisioned domain mutations and scoped change envelopes. Names are illustrative, not final schema.

## 5. Reconcile apparent disagreements

1. **Postgres-first vs embedded search:** earlier search/backend reports favor SQL indexes, but the later benchmark establishes a real local alternative. Postgres stays canonical; local authorized library retrieval and online wider catalog retrieval are different decisions. Do not adopt Meilisearch merely because it excels at typo tolerance or select A1 on partial numbers. Retain source sections (Musicat first, external labeled) per reported Dec 7 ADR update; identity-based grouping is optional within an explicit, reversible presentation policy.
2. **PowerSync vs custom local sync:** commit to a persistent read model, not a vendor. Native support/packaging and access invalidation can disqualify a packaged service. A custom cursor using a plain sequence or timestamp can skip late commits. Use an ordered committed boundary, atomic local cursor + data/index apply, snapshot consistency, generation resets and tombstones. Realtime is a wakeup, not recovery. Never replicate full global discovery data by default.
3. **Catalog identity granularity:** backend/recommender simplify to recording and asset, but recording-identity report distinguishes version, release occurrence and timeline compatibility. Use the richer vocabulary as the shared contract; implement only recording/version/provider/asset links initially, nullable and additive. Work, edition graph, assertions and review UX grow when needed. Distinct asset, master, recording and timeline equivalence are not interchangeable. Preserve existing IDs and historical observations.
4. **Backend language:** Go and TS score equally in report's qualitative matrix. Greenfield preference: Go for bounded concurrency and long-lived worker operations. Existing migration preference: prove benefit; keep TS if it meets needs. No language benchmark on representative Musicat load exists. A dedicated worker can be added without moving all API endpoints.
5. **Realtime:** managed transport can be retained but cannot own room state. Recheck grants on commands/snapshots/media resolves; rotate private topic generation on revocation or close sockets with dedicated authority. Use monotonic revision, generation fencing and a common clock. Durable room command effects distinct from ephemeral readiness/health.
6. **Lossless vs synchronized output:** lossless delivery does not guarantee bit-perfect output. Rate correction/time stretch can affect audio. Initial exact-upload room mode, output-aware scheduling and explicit capabilities; bit-perfect mode may need different correction policy. The audio playback report supports this distinction; actual engine/device tests remain required.
7. **Radio now vs recommendation research:** ship basic deterministic client-side seed/artist radio using current eligible library if the product milestone supports it; do not build a competing canonical recommendation subsystem. Introduce event contract before learned personalization. Public graph, audio embeddings and CF are replaceable candidate sources, not launch prerequisites.
8. **Lyrics fallback:** use saved suitable exact-version lyrics first, preserve original TTML timing, credits and manual overrides. External lookup and persistence require rights and private-data consent; wrong-cut ambiguity should abstain. Separate genuine miss from provider outage. Earlier eight-track benchmark is small and no listening alignment was verified in the supplied handoff.

## 6. Non-negotiable correctness and rights

- Selected source never silently changes to another cut. Same MBID/ISRC/title/duration/fingerprint is not proof of exact audio or timeline. Fingerprint candidate retrieval and identity decisions are separate; byte/PCM hashes have explicit meanings. No destructive auto-merge; shadow review and reversible assertions first.
- Server never exposes unauthorized metadata via search, counts, recommendations, logs, outbox, cache or media grants. Recheck permission before external disclosure and result publication. Derived caches are scoped. Existing signed links may survive until expiry; offline copies cannot be recalled from a hostile disconnected device. Product must set an explicit lease/online policy, not promise impossible immediate offline revocation.
- Code licenses, provider API rights, recording streaming rights, lyric display/storage, datasets and model checkpoints are independent. Do not deploy an unapproved capability. In particular Essentia's reported MTG model terms are noncommercial; AcoustID hosted terms differ from code/data licenses. MusicBrainz core and ListenBrainz public data are candidates subject to exact field/source review. No provider control bypass or unapproved audio acquisition.
- Durable accepted jobs and user mutations are retry-safe; distinguish local pending, durable commit, and completed effect. Preserve original user intents and exact played reference. Restore drills must cover DB and object inventory, not only SQL backups.

## 7. Implementation sequence (parallel tracks, not one long blocked queue)

### A. Product release safety — proceed now

Use separate reviewable branches and reconcile existing PR stack; preserve unpublished Desktop work. Verify updater cannot install upstream Sonora, external service defaults and privacy disclosures, unsupported actions, search UI loading/error behavior, actionable toasts and branding. Reproduce issues; build/test after benchmark or on separate hardware. Continue Home, queue, playlists, account and basic radio improvements. No architecture overhaul required. Explicitly review YouTube search default and consent; do not treat prior assistant suggestions as owner approval.

### B. Search — finish current work

Continue frozen benchmark without retroactive changes. Compare A0/A0f/A0d/A1, FTS5, Tantivy, Postgres, Meilisearch and Typesense; default/tuned configurations, independent human labels and sensitivity analysis. Report per-category results, resource use, relevance uncertainty and permission failures. Compare first visible UI time separately from search engine timing. Evaluate local index construction and incremental cost alongside sync. Provider orchestration separate test with slow, failed, empty, rate-limited and stale mocked responses. Land reversible bug fix independently where verified.

### C. Catalog contracts and scoped persistence — next structural milestone

Audit real schema and API, select a minimal additive identity model; keep uploads/playlists stable. Create typed authorized catalog projection. Compare PowerSync native integration and custom typed SQLite read-only shadow with identical fixture and correctness oracle; use Electric if finalists fail. No offline mutations until shadow convergence, startup and revocation tests pass. Use existing APIs during transition. Establish catalog and event contracts before multiple features invent IDs.

### D. Durable backend and enrichment — in parallel with C where interfaces permit

Audit current queue and test crashes, lease expiry, stale writes and lost ACKs. Choose recovery mechanism first; evaluate Go/River and TS/Graphile only if actual failure or throughput needs justify. Add dedicated worker using existing database with bounded concurrency; isolate untrusted audio processing. Introduce rights-aware lyrics/metadata/fingerprint jobs with provenance and exact version. No bulk production jobs without approved rights and capacity budget.

### E. Recommendations and rooms — independent product gates

Instrument audible play events and opt-in preferences, deliver basic metadata/seed discovery, then test public graph and licensed embeddings; use learned models only with measured incremental value. For Listen Together, audit current implementation, prototype common clock and authoritative revisions with exact uploads, then measure real output skew and revocation. Do not block all solo improvements on room experiments. External timeline equivalence and crossfade later.

### F. Audio engine and delivery — separate decision gate

Retain the inherited engine until comparative tests show a material benefit from changing it. Benchmark the existing engine, libmpv and Symphonia + CPAL + resampler using the same authorized or synthetic fixtures, network and device profiles. Rodio is an intermediate baseline, not the default production choice. Introduce an engine-independent media descriptor (immutable asset/revision, rendition, trim, duration and temporary transport grant), cancellation generation and presentation clock contract. Separate actual audible progress from decode and submitted PCM; freeze recording position during underruns and expose uncertainty. Lyrics, listening events and rooms consume this common contract. Validate direct R2 ranges, signed-link refresh, truncated responses and cache integrity. Use a scoped persistent compressed-byte cache, bounded PCM queues and a nonblocking output callback; preserve the original asset and no silent substitution. Implement gapless before crossfade; keep normalization, data saver and experimental exclusive output explicit. Do not promise bit-perfect audio from FLAC alone.

Provisional report targets: warm local first audible sample p95 <150 ms; cold remote <1 s at 50 ms RTT and 25 Mbps; cached seek <250 ms; remote seek <750 ms with index; zero inserted/dropped frames on deterministic same-format gapless tests; zero known wrong assets or unauthorized cache reads. These are hypotheses, not measurements. Assess actual Windows/macOS device behavior, codec support, trim, loopback timing, packaging and exact dependency license flags. Compare operational costs of sequential GET and ranges; do not automatically add HLS or a CDN. Do not start timed experiments on the active search benchmark machine.

### G. Production hardening

Authorization and backup/restore integration, packaged builds, observability, budgets and rollback. Scale only against measured load: service catalog 100k/1M, scoped replicas, realistic concurrent users, provider quotas and network profiles. No new infrastructure solely because a report suggested it.

## 8. Unified validation and owner decisions

Reuse one sanitized catalog/identity fixture family, separate independently reviewed relevance labels, and common permission canaries. Include multilingual metadata, version pairs, aliases, overlapping scopes, edits and deletes, worker failures, offline/reconnect and old-client compatibility. Do not reuse tuning data as test data. Keep report-specific thresholds provisional and distinguish engine latency from time to first visible UI, and timeline math from acoustic output. Suggested shared guardrails: zero known unauthorized responses, wrong selected asset substitutions and lost acknowledged intent in regression suites; report confidence intervals and fault coverage rather than claiming proof of zero failure. Reuse current frozen search thresholds rather than replacing them mid-run. Report 100k design and 1M stress results on reference laptop and server hardware separately.

Owner decisions still open: content/provider rights and commercialization; acceptable offline access/revocation window; full library vs bounded residency; like semantics (asset/recording); permissible alternative-source selection; room controller and unavailable-track policy; rate correction vs bit-perfect preference; privacy/retention and recommendation opt-out; budget and actual concurrency goals. These matter more than picking a backend language today.

## 9. Research references and traceability

- `recording-identity.md` §§3–7, 10–11: MusicBrainz schema/redirects, Chromaprint alignment, AcoustID, beets, Music Assistant, identity/evidence boundaries.
- `local-first-sync.md` §§3–7, 9–11: PowerSync WAL/checkpoints, Electric shapes, RxDB reconciliation, cursor late-commit trap, scoped persistence and failure gates.
- `backend-architecture.md` §§3–8, 10–14: Supabase Storage staged lifecycle, Nuclear capabilities, Graphile/River recovery, Temporal, queue/outbox, direct media and deployment.
- `recommendations.md` §§3–9, 12–16: ListenBrainz/Troi, Implicit, LightFM, RecBole, Essentia/MusiCNN, audio model rights and hybrid ranking.
- `listen-together.md` §§3–10, 12–14: Syncplay, Snapcast, Jellyfin, clock math, authoritative timeline, cached realtime authorization and test plan.
- `search/unified-search.md` (reported repository path), and reported benchmark/validation/lifecycle/federated plans on PR #8: search representation, ranking, progressive providers, pending selection.
- `Musicat-Engineering-Notes.md`, `Musicat-Lyrics-Research-and-Handoff.md`: reported baseline and limited lyrics evidence.
- `audio-playback.md` §§3–15: current engine versus libmpv and Symphonia/CPAL; transport, cache, sample-aware clock, gapless, DSP and validation.

Do not overwrite accepted ADRs with this proposal. Add a dated synthesis reference and update roadmap/progress after verifying actual repository state. No code, production migration, dependency adoption or deployment is authorized by this document.
