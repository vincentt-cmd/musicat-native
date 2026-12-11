# Musicat research index

Read the relevant documents before planning or implementation. These are dated research snapshots and reported experiments, not automatically current production facts.

| Document | Scope |
|---|---|
| [Engineering notes](engineering-notes.md) | Backend, playback, architecture references, backups and release gates |
| [Native Studio cloud uploads](studio-cloud-uploads.md) | December 7 reference for the owner uploader: Desktop behavior, source references, the proposed workflow and staging gates. Built in musicat-native #20 and #29 |
| [Cross-session checkpoints](https://github.com/vincentt-cmd/musicat-native/blob/566a595511697526fb501c4f0bdb3c0cfd6f7ac0/docs/research/session-checkpoints.md) | Archived (removed from the tree; link pinned to `566a595`): native migration, CI/CD, later lyrics fixes, cloud requests and rollout |
| [Product roadmap](product-roadmap.md) | Historical December 6 draft: UX ideas, 65-track pilot, proposed priorities. Current roadmap: [ROADMAP](../ROADMAP.md) |
| [Lyrics product plan](lyrics/product-plan.md) | Resolver contract, matching, UX, privacy and benchmark criteria |
| [Lyrics prototype handoff](lyrics/prototype-handoff.md) | Local commits, worker and TTML tests, eight-track benchmark |
| [Provider integrations](lyrics/provider-integrations.md) | Provider APIs, source references, formats and research gaps |
| [Unified search research](search/unified-search.md) | Open-source references, search representation, ranking, federated execution and acceptance plan |
| [Search benchmark methodology](search/benchmark-methodology.md) | Measured library facts and the design for comparing in-client, PostgreSQL, Meilisearch and Typesense search |
| [Search benchmark freeze](search/benchmark-freeze.md) | Hashes, seeds, knobs and fixed numbers frozen before any run, with dated amendments |
| [Search benchmark results](search/benchmark-results.md) | Results as they arrive; no winner until default, tuned and validation runs finish |
| [Search evaluation limitations](search/limitations.md) | What the search evidence can and cannot support |
| [Search validation plan](search/validation-plan.md) | Label audit, human-reviewed queries, recording-identity evaluation |
| [Sync lifecycle plan](search/sync-lifecycle-plan.md) | Install, cache, incremental sync, revocation, network use; OFFSET vs keyset listing |
| [Federated search benchmark design](search/federated-search-benchmark.md) | Provider concurrency, progressive results, cancellation, dedupe, timeouts, failure isolation |
| [Multi-provider search](search/multi-provider-search.md) | What Sonora's provider abstraction needs for concurrent, progressive search |
| [SoundCloud branch review](soundcloud-branch.md) | Upstream's unmerged SoundCloud provider and its compatibility |
| [Reconciliation plan](https://github.com/vincentt-cmd/musicat-native/blob/566a595511697526fb501c4f0bdb3c0cfd6f7ac0/docs/research/reconciliation-plan.md) | Archived (removed from the tree; link pinned to `566a595`): December 7 plan for the open PRs and divergent branches; the PRs it names have since merged or closed |
| [Architecture review roadmap](architecture-review-roadmap.md) and [progress log](architecture-review-progress.md) | Archived December 7 roadmap (decision gates A–D, comparisons owed) and the review's log, including where the paused benchmark stopped |
| [Architecture synthesis](architecture-synthesis.md) | December 7 umbrella proposal: invariants, decision register, parallel tracks. Proposed, not accepted |
| [Architecture reconciliation](architecture-reconciliation.md) | The synthesis read against the records and the code: conflicts, missing dependencies, what Sonora already has, what to leave out |
| [Recording identity](recording-identity.md) | Work, recording, version, release and asset vocabulary; MusicBrainz, Chromaprint, AcoustID, beets, Music Assistant |
| [Local-first sync](local-first-sync.md) | Persistent scoped SQLite catalogue; PowerSync, Electric, RxDB; cursor, tombstone and revocation rules |
| [Backend architecture](backend-architecture.md) | Modular monolith, durable Postgres jobs (River, Graphile), media lifecycle, provider orchestration |
| [Recommendations](recommendations.md) | Catalogue-aware hybrid recommender; ListenBrainz, Implicit, LightFM, audio model rights |
| [Listen Together](listen-together.md) | Server-authoritative timeline, clock math, Realtime authorization; Syncplay, Snapcast, Jellyfin |
| [Audio playback](audio-playback.md) | Engine, range delivery, cache, gapless, position semantics; Symphonia, CPAL, libmpv |
| [Sonora Sessions review](listen-together/sonora-sessions-review.md) | Client and server read for Musicat Listen Together: AGPL, protocol, auth, Supabase, identity, authorization, clock, queue, reconnection, deployment |
| [Musicat audio cache](musicat-audio-cache.md) | Sonora's vault for a Musicat cache and offline downloads: keys, account scope, sign-out, eviction, revocation |
| [PowerSync feasibility](powersync-feasibility.md) | Whether PowerSync's Rust SDK can live inside the native client (gate B) |
| [Lyrics queue validation](lyrics-queue-validation.md) | `lyrics_jobs` crash recovery, leases and idempotency: code reading done, runtime cases planned |
| [Research checked against code](research-vs-code.md) | Conflicts and defects found, plus first milestones for audio, recommendations and Listen Together |
| [Security findings](security-findings.md) | Prioritised security and data-integrity findings, with where each fix stands |

Goals and priorities are in the current [ROADMAP.md](../ROADMAP.md). The December 7 overview is [ARCHITECTURE.md](../ARCHITECTURE.md) and technology choices are in [decisions/](../decisions/README.md).

When snapshots disagree, inspect current code and deployment evidence. Preserve earlier results with dates and append newer findings rather than silently replacing history. Verify API and licensing claims before use; distinguish source-code availability from content rights. Keep credentials and private metadata out of documentation.
