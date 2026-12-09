# Musicat roadmap

> **Archived December 9, 2026.** This is the December 7 roadmap of the architecture review,
> first added as `docs/ROADMAP.md` in musicat-native #8, extended by musicat-native #13 (long-term
> tracks, approved investigations), and moved here, unchanged apart from relative links, below this note so that only one
> roadmap is current. The current goals, priorities and done criteria are in
> [docs/ROADMAP.md](../ROADMAP.md) (added by musicat-native #60). The "Native client" and
> "Backend and release" rows below describe pull requests and deployments as they stood on
> December 7; many have since merged, closed or changed, so check GitHub. What stays open as
> research, not as a scheduled task: the four decision gates and records 0004, 0005, 0008 and 0009
> (still Proposed), the comparisons still owed, the long-term tracks and investigations with their
> owner decisions (see the [reconciliation](architecture-reconciliation.md)), and the paused search benchmark (see the
> [progress log](architecture-review-progress.md)). If any of them is picked up, it moves into
> the current roadmap rather than being tracked here.

Updated December 7, 2026. The order of work and what each step waits for. What has actually
happened is in [PROGRESS.md](architecture-review-progress.md). The December 6 draft is kept in
[research/product-roadmap.md](product-roadmap.md) as history.

Product work and architecture work run side by side. Product steps below do not wait for the
search benchmark or the long-term research unless their row says so.

## Native client

| Step | What | Status | Waits for |
|---|---|---|---|
| 1 | Merge Sonora `main` at `6961ec50` (#5) | Open, checks green | Review. `main` has 11 docs commits the branch lacks, and both changed `AGENTS.md`. |
| 2 | Welcome screen with sign-in and invite sign-up (#6) | Open, checks green, stacked on #5 | Step 1 |
| 3 | Unified search, Musicat first and outside sources in sections (#9) | Draft, checks green, stacked on #6 | Review as product work over today's in-memory matching. It must not fix an engine (gate A) or a fan-out that gate D cannot replace. |
| 4 | Release safety: Sonora's updater, counter and default services off (#11) | Draft, stacked on #9 | Backlog P0 items 1–2 |
| 5 | The rest of backlog P0, then P1: Home, basic client-side radio, queue, account section ([product backlog, #10](https://github.com/vincentt-cmd/musicat-native/pull/10)) | #10 open for review | P0 before any friend runs a native build |
| 6 | Feature gap against Desktop: requests, inbox, owner tools, Listen Together | Not started | Backlog P2. Listen Together also waits for the long-term track below. |

Docs-only pull requests: #7 (lyrics handoff), #8 (this review), #10 (backlog).

## Architecture review (in progress)

| Phase | What | Status |
|---|---|---|
| 1 | Assess repositories, preserve research, write architecture, roadmap, progress and decision records | Done December 7, 2026 |
| 2 | Search and data evidence, organised as four decision gates (below) | In progress. Frozen library benchmark running since December 7 |
| 3 | Accept or reject each proposal in [decisions/](../decisions/README.md) from the evidence | Gate by gate, as each gate's evidence is complete |

### Decision gates

Four separate architectural questions. Each gate is decided on its own evidence. A gate does not
wait for another gate unless the table says so. Where one gate's answer depends on another's,
the first is decided **conditionally**: "if the catalogue is searched on the server, X; if on the
client, Y". The other gate then picks the branch. Progress in one area is not held up by an
unfinished investigation in another.

| Gate | Question | Record | Evidence it needs (must-have) | Does not wait for |
|---|---|---|---|---|
| A. Internal search | How Musicat's own library is matched and ranked, and with which engine, for each possible placement (client or server) | [0004](../decisions/0004-library-search-engine.md) | Frozen benchmark, default and tuned; sensitivity re-scoring; human-reviewed final set | B (placement is B's answer; A gives one choice per placement), C, D |
| B. Local-first sync | Whether clients hold the catalogue (all of it, or a per-user subset such as likes, playlists and offline tracks) and how it stays fresh, deleted and revoked | [0008](../decisions/0008-catalogue-sync-and-local-cache.md) | OFFSET vs keyset vs snapshot listing at T2/T3; install, warm start, incremental sync, revocation and daily bytes at T2 on two network profiles | A's ranking choice, C, D |
| C. Recording identity | What makes two rows the same recording, and how cuts (studio, live, acoustic, remaster, clean, explicit, edit) are kept apart | [0009](../decisions/0009-recording-identity.md) | Identity matching with title and artist, then + duration, + ISRC, + release, on about 500 MusicBrainz groups plus T0; human check of a sample | A, B, D |
| D. Federated search | How provider searches run, merge and fail alongside Musicat's results | [0005](../decisions/0005-unified-search-across-providers.md) | Mock-provider tests of cancellation, timeouts, failure isolation and progressive results against Sonora's search code | A and B. The Musicat section is a black box with a measured latency. Dedupe waits for C |

### What is deliberately not done unless results are close

Each item below can only refine a decision. None can reverse one unless the must-have evidence
comes out near a threshold:

- a second human reviewer;
- lifecycle scenarios S2 (crash safety), S9 (long offline) and S10 (concurrent installs);
- pagination variants P3, P4 and P6;
- the home Wi-Fi network profile and T1 lifecycle runs;
- identity groups beyond about 500;
- a low-end client device run;
- repeat runs on other days.

Each is taken up only if a must-have result lands within the measurement noise of a threshold or
of another candidate.

Superseded note: phase 2 once listed four owner blockers. They were resolved on December 7 (see
[PROGRESS.md](architecture-review-progress.md)).

## Long-term engineering direction (proposed)

Added December 7, 2026 from [the architecture synthesis](architecture-synthesis.md) and
its six reports, reconciled with the records and the code in
[research/architecture-reconciliation.md](architecture-reconciliation.md). This is the
proposed direction, not an authorization. No new infrastructure, backend rewrite or production
migration follows from it. Each item becomes in force only through a record.

**In force** = an accepted record or existing code. **Proposed** = recommended, not built on as
decided. **Experiment** = bounded test that produces evidence and changes nothing in production.

| Track | In force | Proposed | Next experiment or step | Waits for |
|---|---|---|---|---|
| Recording identity | Exact playback by upload UUID (0002) | The research's identity vocabulary; recording, version, provider and asset links, nullable and additive | Gate C as planned | Nothing. Fingerprinting stays out until gate C and a rights decision. |
| Local data and sync | Postgres authoritative (0001); Sonora's `state.sqlite` and `cache.sqlite` (FTS5 built in), which already persists the listing per provider | A persistent, permission-scoped local catalogue; PowerSync and a custom cursor are both gate B candidates | Gate B as planned, plus a PowerSync native-integration feasibility check (Rust client, packaging beside Sonora's SQLite, FTS5, revocation) | Gate B. The existing cursor (`updated_at`) and tombstones (`track_removals`) carry risks recorded in 0008; any fix is a reviewed migration. |
| Backend and workers | Edge Functions; durable jobs in Postgres (0006, 0007) | A dedicated worker; River or Graphile; Go only through a new record | Approved: crash recovery, lease and idempotency test of `lyrics_jobs` on the local stack | A measured 0006 or 0007 trigger before any new host |
| Search | Musicat first, outside sources in sections (0005 update) | Engine per placement (0004); fan-out mechanism (0005) | The frozen benchmark, unchanged; then the federated benchmark | Gates A and D |
| Audio delivery and engine | R2 and signed URLs (0002); owner decision: keep Sonora's Symphonia and CPAL engine (gapless, ranged seek). Position = samples drawn by the output, no latency correction. | An output-latency correction if measurement shows one is needed; a Musicat shelf in the kept-track vault, scoped per account | Measure the incumbent against the report's provisional targets, including position against the speaker by loopback. libmpv only if it misses one. | A machine not running the benchmark. The Musicat cache waits for the downloads decision. |
| Recommendations | Owner decision: basic client-side radio, no permanent architecture | A play event contract before any learned model | Implement Sonora's `Radio` for Musicat (backlog item 9) | A server-side play event for anything beyond radio |
| Listen Together | Desktop's rooms on private Supabase Realtime, kept during the transition. Owner: no Desktop and native shared rooms; host-controlled playback by default, optional shared controls, members may add to the queue, host-only moderation; authenticated Musicat accounts only | Leading candidate: Sonora's session client with an adapted `sonorahq/sonora-sessions` (AGPL-3.0, licence review done) | After the benchmark: a local prototype only, never publicly hosted. Release requirements in the review's section 13, including immediate removal of a member. Licence files and a security-advisory check before any distribution or hosting | The review; a measured device latency. Hosting a server needs the owner's approval. |
| Production hardening | The `backup` function as today | Restore drills covering database and objects; observability; budgets | None scheduled | Friends release decision |

Owner decisions of December 7 behind this table: Sonora's implementation takes precedence over
the research's assumptions; YouTube Music search stays on by default with a disclosure and a
persistent switch; Desktop's silent YouTube stand-in is replaced by a choice the listener makes.
Details and findings are in [section 8 of the reconciliation](architecture-reconciliation.md#8-owner-decisions-and-follow-up-findings-december-7).
Research is not repeated without a specific unresolved question, and its scope is not expanded
further (owner, December 7). After the benchmark only the four planned experiments run: lyrics
queue fault tests, PowerSync Windows compatibility, the local Sonora Sessions prototype, and
wired and Bluetooth latency measurements.

### Investigations approved December 7

Each answers one named question. None touches production, the frozen benchmark or the product
branches.

| Investigation | Question | Status |
|---|---|---|
| Kept tracks per account | Are Musicat's cached and downloaded tracks isolated by account? | Answered from code: Musicat keeps nothing today, and encryption does not isolate accounts. Owner rules recorded (30-day download authorization, sign-out removal with confirmation, configurable limits). Per-account keys: one vault and keychain entry per account, approved subject to runtime validation ([musicat-audio-cache](musicat-audio-cache.md)). |
| Position semantics | What does the reported position represent, and does it include output latency? | Answered from code: the consumed position (samples handed to the output), not the presented one. Wired and Bluetooth measurement planned after the benchmark ([reconciliation 8.6](architecture-reconciliation.md#86-plan-output-latency-measurement-after-the-search-benchmark)). No fixed correction. |
| Session client review | Can Sonora's session client run on Musicat-controlled infrastructure? | Done ([review](listen-together/sonora-sessions-review.md)), licence review included. Owner decisions on roles and authentication recorded (section 13). Next: a local prototype after the benchmark. Nothing hosted. |
| Lyrics queue faults | Does `lyrics_jobs` recover from crashes, honour leases and stay idempotent? | Code reading done ([validation](lyrics-queue-validation.md)). Owner rule: an expired-lease worker publishes nothing, and attempts are bounded. Runtime cases run against the lock-fix branch after the benchmark. |
| PowerSync feasibility | Can PowerSync integrate natively with the Rust client? | In progress ([feasibility](powersync-feasibility.md)). Its default `rusqlite 0.39` conflicts with Sonora's 0.43. The isolated Windows experiment waits for the benchmark. No dependency downgrades or workarounds. Still a gate B candidate. |

Left out on purpose until a trigger is measured: a libmpv engine, a Go/TypeScript bake-off,
PowerSync, an outbox, Chromaprint and AcoustID, a work and edition graph, room fencing across
instances, learned recommenders, Temporal, Redis, an ANN service, sharding. Kubernetes, early
microservices and a graph database are not planned. Reasons and triggers are in the
[reconciliation](architecture-reconciliation.md#5-complexity-to-leave-out-now).

## Comparisons still owed

- Electron, Tauri and native on one machine: cold start, idle memory, first audio, fullscreen
  lyrics CPU, seek and transitions ([0003](../decisions/0003-native-client-on-sonora.md)).
- Lyrics providers on the album and edit pairs, checked by ear
  ([research/lyrics/prototype-handoff.md](lyrics/prototype-handoff.md)).

## Backend and release

- Musicat Desktop: replace the silent YouTube stand-in for a failed SoundCloud track with an
  alternative the listener chooses, keeping the selected recording's identity
  (`src/features/player/engine/streamResolver.ts`). Owner decision, December 7. Not started.
  Native comes first: this is scheduled after native P0 unless the owner pulls it forward. Desktop
  gets no other substantial work except immediate correctness or security fixes.

- Deploy or drop `music-app` `lyrics-candidates` (`cc618b8`): pending, ready and none in the
  lyrics response. The native client's pending-lyrics rechecks depend on it.
- Verify whether the mixed-source playlists migration and the updated backup function are live.
- The friends release stays paused. Open checks: one real invite redemption from a packaged
  build, the packaged build launched, and the stage 6 follow-up tests.

## Not planned

- Deploying a search engine, a Fastify service or standalone workers before their records are
  accepted.
- Adopting any dependency, service or migration named in the December 7 research before a record
  accepts it.
- Merging recordings across providers by title and artist.
