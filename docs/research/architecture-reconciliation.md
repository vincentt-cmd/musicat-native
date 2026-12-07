# Reconciling the December 7 architecture research

December 7, 2026. A mapping, not a decision. It changes no record's status, authorizes no code,
migration, dependency or deployment, and does not touch the frozen search benchmark.

Inputs: [the synthesis](architecture-synthesis.md) and the six reports it summarizes
([recording identity](recording-identity.md), [local-first sync](local-first-sync.md),
[backend architecture](backend-architecture.md), [recommendations](recommendations.md),
[Listen Together](listen-together.md), [audio playback](audio-playback.md)), read against the
records in [decisions/](../decisions/README.md), the [roadmap](../ROADMAP.md), the product
backlog on PR #10 and the code.

## 1. How to read the status words

| Word | Meaning here |
|---|---|
| **In force** | An accepted record, or behaviour the code already has. Plans build on it. |
| **Proposed** | A direction the research recommends. Not built on as if decided. Becomes in force only through a record. |
| **Experiment** | A bounded test that produces evidence for a record. It changes no production system. |
| **Deferred** | Nothing happens until the named trigger is measured. |
| **Not now** | Left out of the plan. Revisit only for a concrete requirement. |

Evidence labels follow the records: **measured** (with date and source), **read from code**
(with a path), **reported** (someone's earlier note, not re-run), **assumed**.

## 2. What the research did not see

Every report states that it did not audit a Musicat repository. All six worked from the
December 6 engineering notes, which describe the Electron Desktop as the listener app. The
native client is a Sonora fork (record [0003](../decisions/0003-native-client-on-sonora.md)), and
Sonora already has much of what the reports propose to build or to compare. Read from code on
`upstream-sync` (Sonora `main` at `6961ec50`), December 7:

| The research proposes | Sonora already has | Where | Consequence |
|---|---|---|---|
| Compare the existing engine, libmpv and Symphonia + CPAL | The existing engine **is** Symphonia + CPAL, on pinned Sonora forks of Symphonia and rodio | `Cargo.toml`, `crates/engine`, `crates/sound` | The three-way comparison is really "the incumbent against libmpv". Run it only if the incumbent fails a measured target. |
| Gapless before crossfade | A gapless join is built into the engine. There is no crossfade for Musicat tracks. | `crates/engine/src/lib.rs` | Gapless is something to measure, not to build. Crossfade is backlog item 22. |
| Range reads with recovery, no splicing of different files | Resumable ranged downloads that ask again from the first missing byte, never join two files, and seek by byte or by estimated position | `crates/sound/src/ranged.rs`, `crates/sound/src/stream.rs` | Range recovery exists. Signed-link expiry during a long seek is the part to test. |
| A scoped, persistent compressed-byte cache | Kept tracks: a size-limited cache plus downloads, each sealed with ChaCha20-Poly1305, keyed file names, master key in the OS keychain | `crates/music/src/vault.rs` | Reuse. Not checked: whether the cache is separated per account. |
| A persistent local SQLite read model | `state.sqlite` and `cache.sqlite` with a WAL connection pool. The bundled SQLite is built with FTS5. | `crates/storage`, `libsqlite3-sys` 0.40 `build.rs` | A local catalogue would live here, not in a new store. FTS5 needs no extra packaging. |
| Explicit provider capabilities | A typed capability registry (`Features`) with traits such as `Radio`, `CollectionRadio`, `PlaylistOrder` | `crates/music/src/features.rs` | Use it. Do not add a second registry. |
| Basic seed or artist radio | The `Radio` trait and station rules that top up a queue and drop a station that keeps coming back empty | `crates/music/src/features.rs`, `crates/logic/src/station.rs` | Backlog item 9 implements `Radio` in `crates/musicat`. |
| Listening events | A local play log (`plays`) with undo, plus scrobbling to ListenBrainz with MBIDs and ISRCs | `crates/state/src/history.rs`, `crates/scrobble` | The local event exists. A server-side event is missing (section 4). |
| A common clock, a shared timeline, drift correction | Sonora Session: a WebSocket client that samples the server's clock and keeps the shortest round trip, drift tolerances, a shared queue of upcoming tracks | `crates/state/src/listening/` | The client side exists. Its server is Sonora's (`wss://sessions.sonorahq.org/ws`), which backlog item 2 turns off for Musicat. |

Two more facts the reports could not have known:

- Desktop's Listen Together already uses private Supabase Realtime channels (read from code:
  `src/features/listen-together/engine/session.ts` in Musicat Desktop).
- Desktop silently plays a YouTube stand-in when a SoundCloud track fails to resolve (read from
  code: `src/features/player/engine/streamResolver.ts`, lines 117–125). That breaks the
  research's "no silent substitution" rule for external tracks. Musicat uploads are not
  affected. The native search branch (#9) offers another version only as the listener's choice.

## 3. Direction by direction

### 3.1 Recording identity and exact asset selection

- **In force:** exact playback by stable upload UUID, never resolved by title
  ([0002](../decisions/0002-r2-media-and-exact-recording-playback.md)). In the native client a
  Musicat track is addressed as `musicat://track/<upload uuid>` (`crates/musicat/src/lib.rs`).
- **Proposed:** the research's vocabulary (work, recording, version, release, source listing,
  asset, timeline compatibility) as shared language. Gate C
  ([0009](../decisions/0009-recording-identity.md)) decides what to implement. The synthesis
  itself narrows the first step to recording, version, provider and asset links, nullable and
  additive.
- **Experiment:** gate C as planned (options A–D, about 500 MusicBrainz groups plus T0).
- **Conflict:** the synthesis lists Chromaprint as a prototype. Record 0009 places audio
  fingerprinting (option E) out of scope for now. **Reconciled:** fingerprinting stays out until
  gate C reports and the owner approves the audio rights. It is not added to gate C.
- **Missing:** no upload has an ISRC (measured December 7). MusicBrainz enrichment needs a review
  of fields and licenses before any data is stored.

### 3.2 Persistent local SQLite and incremental sync

- **In force:** Postgres is authoritative ([0001](../decisions/0001-supabase-postgres-system-of-record.md)).
  Clients hold the listing in memory and re-download it to see any change (read from code,
  [0008](../decisions/0008-catalogue-sync-and-local-cache.md)).
- **Conflict:** the synthesis marks "persistent SQLite read model" as *adopt direction*. Gate B
  has not decided whether clients hold the catalogue at all (its option C caches nothing).
  **Reconciled:** a persistent local store for a listener's **own** state (likes, playlists,
  history, kept tracks) is consistent with every gate B outcome and already exists in Sonora.
  Whether the **catalogue** is resident stays gate B's question. The synthesis's direction is
  recorded as proposed, not adopted.
- **Proposed, after gate B:** compare PowerSync and a custom typed cursor on the same fixture.
  Not checked, and a likely disqualifier: whether PowerSync has a supported Rust client that fits
  this crate layout. The research's protocol rules (ordered commit boundary, atomic cursor and
  data apply, tombstones, generation resets, realtime only as a wake-up) apply to either.
- **Missing:** a server change feed (cursor and tombstones) is a production migration. Record
  0008 already requires it to go through review. Nothing here applies one.

### 3.3 Modular backend and durable workers

- **In force:** PostgREST plus Edge Functions; durable jobs in Postgres (`lyrics_jobs`, lease,
  retry) ([0006](../decisions/0006-backend-runtime.md), [0007](../decisions/0007-background-workers.md)).
- **Conflict:** the synthesis marks dedicated workers as *adopt direction* and proposes Go
  against TypeScript. Records 0006 and 0007 are deferred until a measured trigger (a job past the
  function's time limit, a queue that falls behind, work an Edge Function cannot run). Record
  0006 compares only Edge Functions and Fastify. **Reconciled:** the triggers stand. The research
  supplies the method to use once one fires: a failure test of the existing queue (crash, lease
  expiry, stale write, lost acknowledgement) first, then River against Graphile only if that test
  fails. If Go becomes a real option, it needs a new record that supersedes 0006.
- **Experiment, cheap and independent:** the queue fault test on the local real stack. It needs
  no new infrastructure and answers the first question either way.
- **Not now:** an outbox table, Temporal, Redis. There is no consumer for an outbox yet.

### 3.4 Progressive multi-provider search

- **In force, owner rule of December 7:** Musicat results first, each external source in its own
  labelled section, no silent substitution ([0005](../decisions/0005-unified-search-across-providers.md)).
  The synthesis agrees.
- **Experiment, running:** the frozen library benchmark (gate A). This document does not change
  it. The early T1 numbers the synthesis quotes match
  [benchmark-results](search/benchmark-results.md) and are partial default runs, not a winner.
- **Reuse:** Sonora's search state already debounces, cancels and shows partial results for one
  provider ([multi-provider-search](search/multi-provider-search.md)). Gate D measures the
  fan-out against it.
- **Product work continues:** #9 can be reviewed as product work on today's in-memory matching,
  provided it fixes neither an engine (gate A) nor a fan-out design that gate D cannot replace.

### 3.5 Direct authorized audio delivery and the engine

- **In force:** R2 media, a signed URL per authorized upload
  ([0002](../decisions/0002-r2-media-and-exact-recording-playback.md)); Sonora's one engine for
  every provider (AGENTS.md).
- **Unnecessary as written:** the engine comparison (section 2). **Reconciled:** measure the
  incumbent against the report's provisional targets (warm first sample, cold start at a stated
  round-trip time, cached and remote seek, gapless frame accuracy). Compare it with libmpv only
  if it misses one. libmpv would also add a packaged C dependency with its own license terms.
- **Missing, and needed by three features:** a statement of what the engine's position means:
  decoded, queued or audible. Lyrics timing, Listen Together and listening events all consume
  it. Not checked: whether Sonora's position accounts for output latency.
- **Constraint:** no timed audio experiment on the machine running the search benchmark.

### 3.6 Hybrid, catalogue-aware recommendations

- **In force, owner decision of December 7 (PR #10):** after P0, a basic client-side radio over
  the existing library, with no permanent recommendation architecture. The synthesis agrees.
- **Reuse:** the `Radio` capability and station rules (section 2).
- **Proposed, later:** a listening event contract before any learned model. It needs the
  server-side play event the backlog parks on the synchronization investigation.
- **Not now:** a public listening graph, audio embeddings, ALS, LightFM. Essentia's model terms
  are reported as noncommercial.

### 3.7 Server-authoritative Listen Together

- **In force:** Desktop's Listen Together on private Supabase Realtime. Native has none for
  Musicat. The backlog parks it on the synchronization investigation.
- **Proposed:** the research's model, an authoritative timeline with revisions, a common clock,
  exact uploads only and transport-independent messages. The research is the investigation's
  main input.
- **Reuse:** Sonora Session's client-side clock sampling and drift handling. Its wire format is
  a reference. Its server is not usable as is: a third party's server, and off by default
  (backlog item 2).
- **Risk to check before reuse:** the research reports that Realtime broadcast authorization is
  cached, so removing a member in Postgres does not end their receive access at once. That
  applies to Desktop's current channels too. Reported, not tested.
- **Experiment, later:** clock and drift measurement with exact uploads, after the engine's
  position semantics are known (3.5).

## 4. Missing dependencies

Things one or more directions need that nothing in the plan supplies yet:

1. **Owner decisions on rights** (lyrics storage and display, MusicBrainz fields, AcoustID,
   audio models). They gate every enrichment job and are independent of engineering.
2. **A server change feed** (cursor, tombstones) for any incremental sync. A reviewed migration.
3. **A server-side play event.** Recommendations, cross-device history and "play again" need it.
   The local log exists.
4. **Engine position semantics** (3.5). Lyrics, rooms and listening events wait on it.
5. **A Musicat-authorized session coordinator** if native Listen Together reuses Sonora's
   client. None exists.
6. **The upstream sync (#5)**. Product branches #6, #9 and #11 build on it.
7. **A second machine or a quiet window** for timed audio experiments while the benchmark runs.

## 5. Complexity to leave out now

At 340 tracks and 4 accounts (measured December 7), the following add cost without a measured
need. Each stays in the research for when its trigger arrives.

| Item | Why not now | Trigger |
|---|---|---|
| libmpv engine comparison | The incumbent is already the Rust candidate | The incumbent misses a measured target |
| Go against TypeScript bake-off | No long-running backend workload exists | A 0006 or 0007 trigger |
| PowerSync integration | Gate B has not chosen residency | Gate B chooses a resident catalogue |
| Six shared contracts designed up front | Today `PlayableRef` is the upload UUID | A second consumer needs the same contract |
| Outbox | No replay consumer | Sync or a worker needs replayable changes |
| Chromaprint, AcoustID | Out of scope in 0009; rights unapproved | Gate C plus rights approval |
| Work, release and edition graph | Gate C decides the first identity step | Gate C's results |
| Room generation fencing, multi-instance authority | One region, tens of listeners | A second coordinator instance |
| Recommender models and public graph | No event data; owner chose basic radio | Event contract plus enough data |

## 6. Owner decisions

From the synthesis, still open: content and provider rights; the offline access and revocation
window; full library or bounded residency; what a like attaches to (upload or recording); which
alternative sources a listener may pick; the room controller and unavailable-track policy; rate
correction against bit-perfect output; privacy, retention and recommendation opt-out; budget and
concurrency goals.

Raised by this reconciliation:

1. **YouTube Music search on by default.** PR #10 records it as an owner decision of December 7,
   with a disclosure and a persistent switch. The synthesis asks that it be confirmed rather than
   taken from an assistant's suggestion. Confirm or change.
2. **Desktop's silent YouTube stand-in** for failed SoundCloud tracks. Keep it in Desktop, ask
   first, or remove it.
3. **Listen Together between Desktop and native.** Whether a room must hold both clients decides
   whether native speaks Desktop's Realtime protocol or both move to a new one.
4. **Sonora Session's server.** Off for Musicat (backlog item 2). Reuse only the client, or drop
   the feature until Musicat has its own coordinator.

## 7. What this changes in the docs

- The research is preserved unchanged under `docs/research/`.
- [ROADMAP](../ROADMAP.md) gains a long-term section with a status per track, and its product
  rows are brought up to date with PRs #7, #9, #10 and #11.
- [PROGRESS](../PROGRESS.md) gains an entry.
- No record's status changes. The records index points here.
