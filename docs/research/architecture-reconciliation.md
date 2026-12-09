# Reconciling the December 7 architecture research

December 7, 2026. A mapping, not a decision. It changes no record's status, authorizes no code,
migration, dependency or deployment, and does not touch the frozen search benchmark.

Inputs: [the synthesis](architecture-synthesis.md) and the six reports it summarizes
([recording identity](recording-identity.md), [local-first sync](local-first-sync.md),
[backend architecture](backend-architecture.md), [recommendations](recommendations.md),
[Listen Together](listen-together.md), [audio playback](audio-playback.md)), read against the
records in [decisions/](../decisions/README.md), the [roadmap](architecture-review-roadmap.md), the product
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
| A scoped, persistent compressed-byte cache | Kept tracks: a size-limited cache plus downloads, each sealed with ChaCha20-Poly1305, keyed file names, master key in the OS keychain. A provider opts in with a shelf, optionally scoped per account. | `crates/music/src/vault.rs` | Reuse. The Musicat provider does not use it yet (section 8.2). |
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
  The native client keeps the whole listing as one JSON value in `cache.sqlite`, keyed by provider
  rather than account, restored at launch and dropped on sign-out, and downloads everything again
  to see a change. Desktop keeps it in memory only. (Corrected; see 8.10 and
  [0008](../decisions/0008-catalogue-sync-and-local-cache.md).)
- **Conflict:** the synthesis marks "persistent SQLite read model" as *adopt direction*. Gate B
  has not decided whether clients hold the catalogue at all (its option C caches nothing).
  **Reconciled:** a persistent local store for a listener's **own** state (likes, playlists,
  history, kept tracks) is consistent with every gate B outcome and already exists in Sonora.
  Whether the **catalogue** is resident stays gate B's question. The synthesis's direction is
  recorded as proposed, not adopted.
- **Proposed, a gate B candidate (owner, December 7):** PowerSync stays a candidate for gate B
  until its native integration is shown feasible or not: a supported client usable from Rust,
  packaging next to Sonora's bundled SQLite and `crates/storage`, FTS5 on the synced tables, and
  revocation. If it fails that check, the custom typed cursor is the remaining candidate. The
  research's protocol rules (ordered commit boundary, atomic cursor and data apply, tombstones,
  generation resets, realtime only as a wake-up) apply to either.
- **Exists, with risks (corrected, see 8.10):** the schema already has a change cursor
  (`tracks.updated_at`, set by a trigger) and tombstones (`track_removals`, 30 days), and the
  legacy Tauri client syncs incrementally with them. Not confirmed on production. The cursor is
  stamped at transaction start, so a late commit can fall behind a client's cursor (the
  research's late-commit trap). `track_removals` is readable by every signed-in user. Any fix is
  a reviewed migration. Nothing here applies one.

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
- **Experiment, approved December 7:** the queue fault test on the local real stack (8.5). It
  needs no new infrastructure and answers the first question either way.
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
- **Owner decision, December 7:** keep this engine; measure and improve it before considering
  a replacement.
- **Unnecessary as written:** the engine comparison (section 2). **Reconciled:** measure the
  incumbent against the report's provisional targets (warm first sample, cold start at a stated
  round-trip time, cached and remote seek, gapless frame accuracy). Compare it with libmpv only
  if it misses one. libmpv would also add a packaged C dependency with its own license terms.
- **Needed by three features:** what the engine's position means. Lyrics timing, Listen
  Together and listening events all consume it. Answered from code in 8.3: samples drawn by the
  output, not corrected for output latency. The size of that gap on real devices is still open.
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
- **Reuse, owner decision of December 7:** Sonora Session's client is the starting point, on
  infrastructure Musicat controls. Sonora's own server stays off (backlog item 2). The review in
  8.4 comes before any replacement is proposed. Desktop and native need not share rooms.
- **Risk to check before reuse:** the research reports that Realtime broadcast authorization is
  cached, so removing a member in Postgres does not end their receive access at once. That
  applies to Desktop's current channels too. Reported, not tested.
- **Experiment, later:** clock and drift measurement with exact uploads, after the engine's
  position semantics are known (3.5).

## 4. Missing dependencies

Things one or more directions need that nothing in the plan supplies yet:

1. **Owner decisions on rights** (lyrics storage and display, MusicBrainz fields, AcoustID,
   audio models). They gate every enrichment job and are independent of engineering.
2. **A commit-ordered change cursor** for any incremental sync. A cursor and tombstones exist,
   but the cursor can skip late commits and the tombstones leak ids (3.2). Fixes are reviewed
   migrations.
3. **A server-side play event.** Recommendations, cross-device history and "play again" need it.
   The local log exists.
4. **Engine position semantics** (3.5). Answered from code (8.3). The measured device latency
   is still open.
5. **A Musicat-authorized session coordinator** for native Listen Together. None exists.
   `sonorahq/sonora-sessions` is the candidate to review (8.4).
6. **The upstream sync (#5)**. Product branches #6, #9 and #11 build on it.
7. **A second machine or a quiet window** for timed audio experiments while the benchmark runs.

## 5. Complexity to leave out now

At 340 tracks and 4 accounts (measured December 7), the following add cost without a measured
need. Each stays in the research for when its trigger arrives.

| Item | Why not now | Trigger |
|---|---|---|
| libmpv engine comparison | The incumbent is already the Rust candidate | The incumbent misses a measured target |
| Go against TypeScript bake-off | No long-running backend workload exists | A 0006 or 0007 trigger |
| PowerSync integration (the feasibility check stays in) | Gate B has not chosen residency | Gate B chooses a resident catalogue and PowerSync passes the feasibility check |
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

Raised by this reconciliation (all four answered on December 7; see section 8.1):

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
- [ROADMAP](architecture-review-roadmap.md) gains a long-term section with a status per track, and its product
  rows are brought up to date with PRs #7, #9, #10 and #11.
- [PROGRESS](architecture-review-progress.md) gains an entry.
- No record's status changes. The records index points here.
- Later the same day: the owner's decisions and the follow-up findings are in section 8, and the
  roadmap reflects them.

## 8. Owner decisions and follow-up findings, December 7

The owner approved this reconciliation's approach. Where the research and Sonora's actual code
disagree, **the code takes precedence**.

### 8.1 Decisions

1. **YouTube Music search stays on by default**, with a clear disclosure that queries leave
   Musicat and a toggle that persists. Same as backlog item 3 on #10.
   *Superseded since:* from musicat-native `2c7facfa` guest search is always on with no switch,
   and what it sends is disclosed in `docs/PRIVACY.md` (backlog on #10, header note).
2. **Desktop's silent YouTube stand-in goes.** When a SoundCloud track fails, Desktop offers an
   alternative the listener may choose, and the selected recording's identity is kept. A change
   to Musicat Desktop (`streamResolver.ts`), not to native.
3. **Desktop and native in one Listen Together room is not a requirement.** Native is the
   long-term client. Desktop keeps its current rooms during the transition. No compatibility
   layer between the two.
4. **Sonora's session client is the starting point for native Listen Together**, on
   infrastructure Musicat controls. It is reviewed before any replacement is proposed
   (section 8.3).

Further directions:

- Keep the Symphonia and CPAL engine. Measure and improve it before considering a replacement.
- Reuse Sonora's SQLite, FTS5, kept-track vault, provider capabilities and `Radio` wherever they
  fit.
- PowerSync stays a gate B candidate until native integration is shown feasible or not (3.2).
- Test the lyrics queue's crash recovery, lease behaviour and idempotency (3.3).
- Accepted records stay as they are. Proposed decisions stay separate from them.
- Research is not repeated without a specific unresolved question. Each open item below names
  its question.
- Nothing here touches the frozen benchmark or the product branches.

### 8.2 Findings: kept tracks and offline downloads per account

Read from code on `musicat-release-safety`, December 7:

- **The Musicat provider keeps nothing.** Its fetch does not override `engine::Fetch::shelf`,
  whose default is `None`, and it reads the response through `Recording::through`, "a source
  that passes through without keeping anything" (`crates/musicat/src/playback.rs`,
  `crates/engine/src/lib.rs`, `crates/music/src/vault.rs`). The only copy is the progressive
  download's spool, an unlinked file that goes when the track is dropped
  (`crates/sound/src/stream.rs`). Musicat audio is therefore neither cached across plays nor
  downloadable today, and there is nothing yet to isolate between accounts.
- **Sonora supports per-account isolation, and some providers use it.** `Shelf::within(scope)`
  scopes ids to an account. Each shelf's provider name goes into every key, so no provider reads
  another's entries. Jellyfin and Plex call `.within(client.identity())`. Spotify, Apple Music
  and Deezer use a provider shelf with no account scope.
- **Consequence for Musicat:** when Musicat gains a cache or downloads (the backlog parks
  downloads on a decision about keeping signed uploads on the device), it must use
  `vault.shelf("musicat").within(<account id>)`, as Jellyfin and Plex do. One vault master key
  is shared by every account on the device, so the scope separates entries, not keys. Not
  checked: whether signing out clears or merely hides an account's entries.

### 8.3 Findings: what the reported position means

Read from code, December 7:

- The engine's position is **the count of samples the output stream has drawn from the track**,
  from where it started: `Mark::at` over `Sink::played` (`crates/engine/src/lib.rs`,
  `crates/sound/src/sink.rs`). The count is updated every 64 samples, so it lags what was drawn
  by under a millisecond. Every position report reads this count.
- It is **not compensated for output latency.** Samples drawn into the device buffer are counted
  before they sound. The default buffer is 2048 frames at 48 kHz, about 43 ms, and is selectable
  from 128 to 4096 frames (`crates/sound/src/output/mod.rs`). The OS mixer, the driver and
  Bluetooth add more, and none of that is measured or subtracted. The reported position
  therefore runs ahead of what is heard by at least one device buffer.
- By construction it is neither the decoder's position nor the download's. It stops advancing
  when the output draws nothing. Not tested: whether it stops during an underrun on every
  platform.
- **Two positions, kept apart.** The *consumed* position is what the engine reports now: samples
  handed to the output. The *presented* position is what the listener hears: consumed minus the
  output path's latency. Lyrics, Listen Together and play events want the presented one. Code and
  docs name which one they mean. No fixed correction is assumed. The default buffer's 43 ms is one
  part of the gap, not the gap, and changes with the buffer setting and the device.
- **Open question, specific:** how far the consumed position runs ahead of the speaker on the
  owner's Windows devices (wired and Bluetooth). Plan in 8.6. cpal reports callback and playback
  instants that might supply a per-device estimate. Whether each platform backend fills them
  meaningfully is not checked.

### 8.4 Review plan: Sonora's session client on Musicat infrastructure

**Done December 7:** [listen-together/sonora-sessions-review.md](listen-together/sonora-sessions-review.md).
The owner named self-hosting or adapting this server the leading candidate. The review finds
adaptation feasible and small. As is, it has no authentication, any member controls playback,
and private-upload titles reach other members. Exact-upload playback and per-listener media
authorization already hold. The plan below is kept as written.

Known now: the client is `crates/state/src/listening/` (about 1,500 lines: link, wire, server
address, session logic). The server is published as `sonorahq/sonora-sessions`, a Rust service
under AGPL-3.0 with a Dockerfile, last pushed November 22, 2026. The client already accepts
another server's address (`SONORA_SESSION_SERVER`, or one set in settings).

The review answers these questions, by reading code only, before anything is proposed:

| Area | Question |
|---|---|
| Protocol | What `wire.rs` sends, and whether it carries anything a Musicat track must not leak (bearer URLs, private metadata) |
| Licensing | What AGPL-3.0 asks of Musicat if it runs a modified server, beside the client's GPL-3.0 |
| Authentication | Whether membership is anything beyond the six-digit code, and where a Supabase account token and a room membership check would go |
| Synchronization | How the clock is sampled and trusted, and how drift is corrected, against the engine's position semantics (8.3) |
| Queue | How the shared queue is ordered and edited, and whether it holds exact upload ids |
| Reconnection | What a client sees after a drop: snapshot, replay or reset |
| Server | State held, persistence, scaling limits, abuse controls, health check |

Hosting the server is new infrastructure. The review proposes. It deploys nothing.

### 8.5 Test plan: the lyrics queue

**Part 1 (code reading) done December 7:** [lyrics-queue-validation.md](lyrics-queue-validation.md).
Claims are atomic and the job row is fenced by lease. Effects on `track_lyrics` are not fenced,
the owner lock can be undone by a running job (a fix is under way on a separate `music-app`
branch), and attempts are uncapped. Part 2, the runtime tests, waits until the benchmark is idle.

Read from code before testing: `lyrics_jobs` in `music-app`. Run on the local real stack only,
never production. Must-have cases: a worker killed mid-job and the job picked up after its lease
expires; two workers on one job; a late write from a worker whose lease expired; a lost
acknowledgement and a retry that must not duplicate effects; an owner correction made while a
job runs. The question it answers: whether the existing queue meets the research's durability
rules, which decides whether record 0007's host question needs reopening at all.

### 8.6 Plan: output-latency measurement (after the search benchmark)

The question: on the owner's devices, how far ahead of the speaker does the consumed position run,
and how much does that differ between devices?

- When: only after the search benchmark has finished, since it needs a build and timed runs.
- Devices: one wired output (onboard or USB) and one Bluetooth headset, each at the default buffer
  and at 512 frames.
- Method: a probe build plays a track with a short click at a known sample, and logs the time the
  engine's consumed position reaches it on the monotonic clock. A loopback cable for the wired
  output, or a microphone at the earpiece for Bluetooth, records the click with timestamps on the
  same clock. The difference is the output path's latency. At least 20 repetitions per setting,
  reporting the median and spread. Also record what cpal's playback instant says, to see whether
  it could supply the correction live.
- What follows: a correction only if the measured gap or the difference between devices matters
  for lyrics or for the 250 ms Listen Together tolerance. It would be measured or queried per
  device, never a constant.

### 8.7 Findings: PowerSync feasibility

[powersync-feasibility.md](powersync-feasibility.md). A Rust SDK exists (`powersync` 0.2.1,
"beta" in its docs, tested only on Linux). With default features it depends on `rusqlite 0.39`,
which cannot share a build with Sonora's `rusqlite 0.43` under Cargo's `links` rule. PowerSync
stays a gate B candidate until a throwaway build with default features off shows whether it can
use Sonora's connections. That build waits for the benchmark.

### 8.8 Findings: audio cache and offline downloads

[musicat-audio-cache.md](musicat-audio-cache.md). Encryption does not isolate accounts: every
account under one OS user shares the vault's master key, and the account scope changes only file
names. Sign-out leaves files in place. Sonora's providers serve a kept track before asking their
server, which for Musicat would skip the `media` function's authorization. Proposed constraints:
scope by account, authorize every online play before using cached bytes, never play cache-only
entries offline, and give downloads an owner-chosen offline lease. These become two separate
proposed backlog items.

### 8.9 Priorities

Native development comes first. The Desktop change (no silent YouTube stand-in) is recorded, small
and correctness-related, and scheduled after native P0 unless the owner pulls it forward. Desktop
gets no other substantial work unless it fixes an immediate correctness or security problem.

### 8.10 Correction, December 7

Sections 3.2 and 4 first said that clients keep the listing only in memory and that the backend
has no change cursor or tombstones. Both repeated the first version of record 0008, which #8 has
since corrected from the code: the native listing is persisted in `cache.sqlite`, and the schema
has `tracks.updated_at` and `track_removals`. The text above is corrected. Two points follow for
this document's own findings:

- The persisted listing, like the vault (8.8), is keyed by provider, not by account. Both need
  the same account partitioning or purge on account switch.
- The PowerSync check in [powersync-feasibility.md](powersync-feasibility.md) is the first part of
  record 0008's packaging and licence check (S0). It does not replace S0's other questions.

### 8.11 Owner decisions, December 7 (third round)

**Listen Together.** Host-controlled playback by default. The host may turn on shared playback
controls. Members may add tracks to the queue. Moderation, ownership transfer and member removal
stay with the host. Only authenticated Musicat accounts may join: a room code is an invitation,
not authentication. Adapting Sonora Sessions stays the leading candidate. A local development
prototype may be built after the benchmark, never publicly hosted or deployed. Before release:
authentication, roles, no private metadata leakage, revisioned state, safe concurrent queue edits,
recovery from missed messages and membership revocation. Requirements and the changes that meet
them: [sessions review, section 13](listen-together/sonora-sessions-review.md#13-owner-decisions-december-7-and-what-they-require).
The AGPL and dependency licence review is complete (section 1 there): all 94 crates are
permissive or offer a permissive choice. A `cargo deny` advisory check goes with the prototype.

**Audio caching.** The automatic streaming cache and explicit offline downloads stay separate.
Storage is scoped per account, and independent per-account keys are investigated (recommended for
the prototype: one vault per Musicat account with its own keychain entry). New online playback is
authorized before cached audio is served. Cache entries never start offline playback. Downloads
get a provisional 30-day offline authorization period. Signing out removes that account's cache
and downloads, with confirmation. Observed revocation invalidates access at once. Storage limits
are configurable. Details: [musicat-audio-cache.md, sections 7–8](musicat-audio-cache.md#7-owner-decisions-december-7).

*Superseded December 9, 2026:* the owner dropped the per-play authorization, let complete cached
songs play offline and removed the 30-day window; songs also download one by one. Current decisions
and their implementation in musicat-native #64 (open, not merged):
[musicat-audio-cache.md, section 9](musicat-audio-cache.md#9-owner-decisions-and-implementation-december-9-2026).

**PowerSync.** Stays a gate B candidate. The isolated Windows packaging and SQLite compatibility
experiment runs after the benchmark. Sonora's dependencies are not downgraded, and no fragile
workaround is introduced to fit it. It is compared with the purpose-built projection on the same
terms.

**Lyrics queue.** Coordinated with the session fixing the lock race. Tests cover stale-worker
fencing, lease expiry, duplicate effects, owner overrides and bounded retry attempts. A worker
whose lease has expired must not publish a result.

**Backlog.** The parked Listen Together entry now names the Musicat-controlled Sonora Sessions
direction (PR #14).

### 8.12 Owner decisions, December 7 (fourth round)

- **Listen Together, corrected:** removing a member immediately revokes their room membership,
  closes their room connection and rejects further commands, including a rejoin with the code.
  Token expiry and periodic account checks are only a backstop for account-level loss of access.
  Today's server falls short of this (it keeps the socket open and allows an immediate rejoin);
  see [the review, section 13](listen-together/sonora-sessions-review.md#13-owner-decisions-december-7-and-what-they-require).
- **Per-account vault approved**, one vault and one keychain entry per Musicat account, subject to
  runtime validation ([musicat-audio-cache.md, section 8](musicat-audio-cache.md#8-investigation-independent-per-account-keys)).
  Not built as of December 9: #64 scopes the shared vault by account instead (section 9 there).
- **Lyrics queue:** the guarded job finish and the attempts cap are coordinated with the lyrics
  worker session.
- **No further research scope.** After the benchmark, only the planned experiments run: lyrics
  queue fault tests, PowerSync Windows compatibility, the local Sonora Sessions prototype, and
  wired and Bluetooth latency measurements.
- **Before the session server is distributed or hosted:** each dependency's LICENSE file checked
  and a security-advisory check (`cargo deny check`) passed. The local prototype is neither.
