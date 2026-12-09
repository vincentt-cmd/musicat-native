# Musicat progress log

> **Archived December 9, 2026.** This is the architecture review's progress log, first added as
> `docs/PROGRESS.md` in musicat-native #8 (with the entries musicat-native #13 added) and moved
> here, unchanged apart from relative links, below this note. Its last entry
> is from December 7, 2026. It is dated evidence, not current status, and it no longer takes new
> entries: current goals and done criteria are in [docs/ROADMAP.md](../ROADMAP.md), and pull
> request and deployment state is read from GitHub. The instruction below to append entries
> applied while the review was running.

The newest entry is first. Each entry says what was done, what was verified and how, and what
is open, so that work can resume from this file without the conversation that produced it.
Append a new entry; do not rewrite an old one.

## December 7, 2026: lyrics job-row fencing and retry bound written

- `music-app` draft PR #4 (`lyrics-worker-finish`, stacked on #3): a run whose lease ran out can't
  write its job row, and a job stops after three runs that didn't finish. It is written with the
  lyrics worker session, which asked for it. Not run and not applied: the SQL and unit tests wait
  for the benchmark. Details in [lyrics-queue-validation.md](lyrics-queue-validation.md#status-of-the-fix-december-7).
- #8's commit `19c17f7e` (security findings, freeze amendment 10, the Typesense result) merged into
  #13. Both PROGRESS entries kept.

## December 7, 2026: member removal corrected; per-account vault approved; scope closed

- Listen Together: removing a member must take effect at once (membership revoked, connection
  closed, further commands and rejoin refused), not through token expiry. Read from code: today's
  server leaves the socket open and allows an immediate rejoin. Recorded in the review's section 13
  and [reconciliation 8.12](architecture-reconciliation.md#812-owner-decisions-december-7-fourth-round).
- Per-account vault with its own keychain entry approved, subject to runtime validation.
- Lyrics: the guarded job finish and the attempts cap are with the lyrics worker session.
- Research scope closed. After the benchmark: the four planned experiments only. Licence files and
  a security-advisory check before the session server is distributed or hosted.

## December 7, 2026: owner decisions on Listen Together, caching, PowerSync and the lyrics queue

Recorded in [reconciliation 8.11](architecture-reconciliation.md#811-owner-decisions-december-7-third-round)
and the documents it links. Docs only. The benchmark kept running; nothing was built or deployed.

### Done

- Listen Together decisions and release requirements: [sessions review, section 13](listen-together/sonora-sessions-review.md#13-owner-decisions-december-7-and-what-they-require).
- Licence review completed: all 94 server crates looked up at their exact versions on crates.io;
  all are permissive or offer a permissive choice.
- Audio cache decisions, and the per-account key investigation (one vault per account recommended):
  [musicat-audio-cache.md](musicat-audio-cache.md#7-owner-decisions-december-7).
- PowerSync constraints: no dependency downgrades or workarounds; objective comparison with D-proj.
- Lyrics queue requirements; test cases 3, 6 and 7 tightened and case 8 added. The lock-fix session
  was sent the requirements.
- Backlog (PR #14): the parked Listen Together row and items 33–34 updated to the decisions.

### Verified, and how

| Finding | How |
|---|---|
| All 94 sessions-server dependencies are permissive or offer a permissive choice | crates.io registry metadata per exact version from `Cargo.lock` |
| Entry keys derive from one master key, provider and salt; the account scope is not part of them | `Shelf::key` in `crates/music/src/vault.rs` |
| The cache has a switch and a size limit in settings; downloads have no limit | `keep_tracks`, `cache_gb` in `crates/state/src/settings.rs` |

### Open, after the benchmark

- Local Listen Together prototype (never hosted), with `cargo deny`.
- PowerSync isolated Windows experiment.
- Lyrics queue runtime cases against the lock-fix branch.
- Output-latency measurement.

## December 7, 2026: Sessions review, vault, PowerSync and lyrics queue investigations

Docs only, on #13. Nothing built, run or deployed. The search benchmark was in a timed run
(`a0 default t3`) throughout, so every check was code or documentation reading.

### Done

- [Sonora Sessions review](listen-together/sonora-sessions-review.md): server
  `sonorahq/sonora-sessions` at `771522ca` and the client read in full. Adapting it is feasible
  and small; it has no authentication and lets any member control playback. Exact-upload playback
  and per-listener media authorization already hold.
- [Musicat audio cache](musicat-audio-cache.md): encryption does not isolate accounts;
  sign-out leaves files; kept tracks are served before the provider is asked. Constraints proposed
  for two separate backlog items.
- [PowerSync feasibility](powersync-feasibility.md): Rust SDK 0.2.1, tested on Linux
  only; its default `rusqlite 0.39` conflicts with Sonora's `0.43`.
- [Lyrics queue validation](lyrics-queue-validation.md), part 1: atomic claims and a
  lease-fenced job row; unfenced `track_lyrics` writes, an owner-lock race (being fixed on a
  separate `music-app` branch) and no attempts cap.
- Reconciliation sections 8.3 to 8.9: consumed and presented positions kept apart, a wired and
  Bluetooth latency measurement plan, native first.

### Verified, and how

| Finding | How |
|---|---|
| The server has no authentication; the six-digit code is the only credential | `src/hub.rs`, `src/socket.rs` |
| 76 of 94 server dependencies are permissive; 18 unchecked | `Cargo.lock` against local crate manifests |
| Musicat covers never leave the client; titles and artists do | `outgoing()` in `crates/state/src/listening/mod.rs`, `MusicProvider::public_art` default |
| The vault's account scope changes file names only, not keys | `crates/music/src/vault.rs` name derivation |
| Jellyfin serves a kept track before contacting its server | `crates/jellyfin/src/playback.rs` `load` |
| `powersync` 0.2.1 depends on `rusqlite 0.39` | Its `Cargo.toml` on docs.rs |
| The `track_lyrics` upsert writes `locked: false` from a lock read at the start of the run | `supabase/functions/media/index.ts` `lyricsWork` |

### Open

- After the benchmark: lyrics queue runtime cases, the PowerSync throwaway build, the output-latency
  measurement, `cargo deny` on the sessions server.
- Owner decisions: room control policy, offline lease window, whether sign-out keeps downloads.

## December 7, 2026: owner decisions on the reconciliation; two questions answered from code

The owner approved the reconciliation's approach: Sonora's implementation takes precedence over
the research's assumptions. Decisions and directions are in
[reconciliation section 8](architecture-reconciliation.md#8-owner-decisions-and-follow-up-findings-december-7)
and the [roadmap](architecture-review-roadmap.md#investigations-approved-december-7).

### Verified, and how

| Finding | How |
|---|---|
| The Musicat provider keeps no audio in the vault: no shelf, `Recording::through` | `crates/musicat/src/playback.rs`, `engine::Fetch::shelf` default, `crates/music/src/vault.rs` |
| Jellyfin and Plex scope their shelves per account with `within`; Spotify, Apple Music and Deezer do not | `.shelf(` call sites |
| Position = samples drawn by the output since the track started, updated every 64 samples, with no output-latency correction; default device buffer 2048 frames (about 43 ms at 48 kHz) | `Mark::at`, `Sink::played`, `crates/sound/src/output/mod.rs` |
| The session server is published: `sonorahq/sonora-sessions`, Rust, AGPL-3.0, with a Dockerfile | `gh api repos/sonorahq/sonora-sessions` |

### Open

- Session client review, lyrics queue fault test, PowerSync feasibility check, loopback
  measurement of position against the speaker.
- Desktop: replace the silent YouTube stand-in with a listener's choice.

## December 7, 2026: long-term research preserved and reconciled

Branch `docs/architecture-synthesis`, stacked on #8. Docs only. No code, migration, dependency
or deployment. The frozen search benchmark and its documents are untouched.

### Done

- Added the architecture synthesis and six research reports unchanged under `docs/research/`
  (recording identity, local-first sync, backend architecture, recommendations, Listen Together,
  audio playback). The engineering notes, lyrics handoff and unified search research they cite
  were already here and are byte-identical, so no second copy was made.
- Wrote [research/architecture-reconciliation.md](architecture-reconciliation.md):
  each direction as in force, proposed or experiment; conflicts with records 0006–0009; missing
  dependencies; what to leave out; owner decisions.
- Added a long-term track table to the [roadmap](architecture-review-roadmap.md#long-term-engineering-direction-proposed)
  and brought its native-client rows up to date with #7, #9, #10 and #11.

### Verified, and how

| Finding | How |
|---|---|
| None of the six reports audited a Musicat repository. They describe Desktop as the listener app. | Each report's evidence section |
| Sonora's engine is Symphonia and CPAL on pinned forks, with a gapless join and resumable ranged seeks | `Cargo.toml`, `crates/engine/src/lib.rs`, `crates/sound/src/ranged.rs` |
| Kept tracks are a sealed, size-limited persistent cache plus downloads | `crates/music/src/vault.rs` |
| The bundled SQLite is built with FTS5 | `libsqlite3-sys` 0.40 `build.rs` |
| A typed capability registry and a `Radio` trait exist | `crates/music/src/features.rs`, `crates/logic/src/station.rs` |
| Sonora Session already samples a server clock and corrects drift, against Sonora's own server | `crates/state/src/listening/` |
| Desktop's Listen Together uses private Supabase Realtime channels | Desktop `src/features/listen-together/engine/session.ts` |
| Desktop silently plays a YouTube stand-in when a SoundCloud track fails | Desktop `src/features/player/engine/streamResolver.ts` lines 117–125 |
| The synthesis's early search numbers match the preserved T1 results | [benchmark-results](search/benchmark-results.md) |
| PR states: #5 and #6 open, checks green; #9 and #11 draft, stacked on #5 | `gh pr view` |

### Open

- Owner decisions listed in the reconciliation, section 6, including re-confirming YouTube Music
  search on by default and Desktop's silent stand-in.
- Not checked: whether kept tracks are separated per account; whether the engine's position
  accounts for output latency; whether PowerSync has a supported Rust client.

## December 7, 2026 (20:56 UTC): benchmark stopped at the owner's request; where to resume

The machine was handed back mid-way through the tuned runs. Nothing is running. The full state, the
exact commands and the order to resume are in `musicat-search-bench/RESUME.md` (commit `0907db6`).
No held-out results have been summarised or reported yet. The engine decision stays open pending
held-out validation.

- **Done:**
  - defaults on T0–T3, including the original Typesense T2 8-client `408` failure, unchanged;
  - tuning, 50 variants. The selections are fixed in `tuned-choice.json`, sha256 `887dda0e…1b8f31`;
  - tuned runs on T0–T2 for all five engines, and on T3 for FTS5 and Tantivy;
  - the T2 permission, concurrency and sync runs on the tuned settings.
- **Failed (a result):** Typesense tuned T1 cold-open pass, `503 Not Ready or Lagging` on key
  creation after `/health` answered ok. Its warm pass stands. The cause is unconfirmed.
- **Interrupted (not a result):** PostgreSQL tuned T3 warm pass, at 3,027 of 8,820 result lines.
  The partial files are set aside.
- **Deferred, in order:**
  1. the remaining tuned T3 runs (PostgreSQL, Meilisearch, Typesense);
  2. the HTTP 408 check;
  3. the Typesense T2 8-client rerun;
  4. the one repeat of the Typesense tuned T1 cold-open pass;
  5. the review self-test;
  6. held-out summaries, then the blind review.
- **Harness change since the defaults** (freeze amendment 10): concurrency runs count errors and keep
  going. They report attempted requests, successes and errors by status. Throughput and latency
  come from answered queries only, and HTTP error responses are excluded from the percentiles.
- **Owner's sealed human queries:** sha256
  `67cb05731b2bd5b18c02bfe890bb31a07d34c843c251382517c094a398df7f45`, 100 queries. Not run yet;
  never used for tuning.

## December 7, 2026: owner-approved fixes prepared; security findings recorded

The owner approved seven items. All are on unmerged branches, and nothing is deployed:

- **Lyrics lock race** (live in media v17): music-app draft PR #3, `lyrics-lock-guard`. Lease-
  and lock-checked RPCs for every publish. Deno unit tests pass; SQL and concurrent Postgres
  tests are written and wait for the benchmark to end. The job-row lease check and the attempts
  cap are a follow-up the PR #13 session is writing, stacked on #3.
- **`track_removals` leak**: music-app branch `track-removals-privacy` (local). Listeners read
  only removals of songs that were shared when they left. Migration `20261207130000`, not
  applied.
- **Duplicates**: music-app branch `duplicates-non-destructive` (local) hides copies instead
  of merging, revokes `merge_track_history`, and allows deletion only of unreferenced hidden
  copies. Desktop local branch `musicat-duplicates-no-merge` removes "Keep the best copy".
- **Musicat radio** (Liner-independent): native branch `musicat-radio` from #9, Sonora's
  `Radio` trait, deterministic, no machine learning. Backlog item 9, coordinated with the
  product session.
- **Security findings**, prioritised: [security-findings.md](security-findings.md).
  Listen Together's unrestricted broadcasting and delayed revocation are P1.
- **PR #8 / #13**: #8 was merged into #13 by an ordinary merge (f1cad6a8), with no force-push.
  Verified: #13 contains #8's head, and the seven research files are byte-identical.
- **Benchmark**: the Typesense 8-client timeout at T2 is recorded as a result, and the rerun
  will be reported separately (freeze amendment 10). The default runs continue at T3.

## December 7, 2026: research reports reconciled with ADRs; two of my own errors corrected

- The seven December 7 research files are preserved under `docs/research/`, byte-identical to
  the owner's copies.
- Four read-only reviews checked them against the code. Their facts are in ADRs 0005, 0007,
  0008 and 0009 and in [research-vs-code.md](research-vs-code.md). All proposals stay
  proposals.
- **Corrected:** ADR 0008 and the sync plan said the native client keeps nothing on disk and
  the backend has no cursor or tombstones. Both were wrong (see the dated notes in each).
  Gate B now compares PowerSync with a purpose-built SQLite projection under one correctness
  oracle (S11), after a PowerSync packaging and licence check (S0).
- Gate C now uses the five-term vocabulary (recording, audio version, provider listing,
  playable asset, timeline compatibility), two-level labels and two merge rates.
- **Found, not fixed (owner decisions still open):** the `track_lyrics` lock race in
  music-app's media function; `track_removals` readable by all; the destructive `keepOnly`
  duplicate merge; My Wave and radio still on Liner's API.
- Already decided by the owner and recorded in draft PR #13: remove Desktop's silent YouTube
  stand-in; native Listen Together starts from Sonora's session client on Musicat-controlled
  infrastructure; keep the engine. `research-vs-code.md` defers to PR #13 where they differ.
- PR #13 (`docs/architecture-synthesis`, stacked on this branch) carries the same research
  commit, here as a byte-identical cherry-pick; a rebase onto this branch drops it cleanly.
- The frozen default runs continue at T3. No winner is selected.

## December 7, 2026: four decision gates; blind review tool ready

- The owner asked for internal search, local-first sync, recording identity and federated search
  to be separate decision gates that do not block each other. They are now gates A–D in
  [ROADMAP](architecture-review-roadmap.md#decision-gates), with records 0004, 0008 (new), 0009 (new) and 0005. Each
  gate lists its must-have evidence. Lower-value experiments run only if a must-have result is
  close to a threshold.
- The blind review tool is built and self-tested (`musicat-search-bench/scripts/review/`).
  **Waiting on the owner:** open `enter-queries.html`, write and seal about 60–100 queries
  before seeing any results, and hand over the file.
- Reporting now includes per-category tables, paired bootstrap intervals and worst-case failures
  (freeze amendment 9; the criteria are unchanged). The human queries are a final set, never
  tuned on, with about 30% sealed until the final decision.
- The frozen default runs continue. No winner is selected.

## December 7, 2026: phase 2, frozen benchmark running; validation phase planned

Production untouched. Every run is local in WSL (`Ubuntu-24.04`, user `bench`, `~/msb`). The
harness and scripts are in the local repo `C:\Users\Owner\Documents\musicat-search-bench`
(commit `9d0dfe6`, no remote). The corpus, queries, labels, T0 export and raw results are never
committed.

### Done

- Harness built (Rust: A0, A0f, A0d, A1, Tantivy, FTS5, PostgreSQL with RLS, Meilisearch with
  tenant tokens, Typesense with scoped keys). It records build/open, cold/warm latency, memory,
  CPU, canary leaks, change visibility, concurrency and revocation.
- Normaliser parity with `textnorm.py` checked over the whole corpus. Four Rust-side
  differences were fixed; 1 field in 4,001,200 still differs (freeze amendment 2).
- Smoke test of all nine candidates on T0. The default runs, T0–T3 plus T2
  sync/leak/concurrency, started at 11:23 UTC (`scripts/wsl/run-defaults.sh`).
- Tuning grid, 10 variants per engine, committed before any tuned or T2 result
  (`scripts/tuning-grid.json`).
- Gateway round-trip baseline measured (unauthenticated, no data).
- Freeze amendments 1–8 written; early T1 default results preserved in
  [benchmark-results](search/benchmark-results.md).
- Owner's supplementary requests of December 7 turned into plans, none run yet:
  [validation plan](search/validation-plan.md) (label audit, human set, recording
  identity), [sync lifecycle and pagination](search/sync-lifecycle-plan.md),
  [federated benchmark design](search/federated-search-benchmark.md),
  [limitations](search/limitations.md).

### Open, in order

1. Finish the default runs; run `sync_payload.py`; run `run-tuning.sh`; run the winning tuned
   variants on every tier; fill in benchmark-results.
2. Validation phase: sensitivity re-scoring, then the human review tool and the owner's queries
   (needs the owner's time), then the MusicBrainz full dump and identity groups.
3. Sync lifecycle and pagination experiments on local database copies.
4. Freeze and run the federated benchmark.
5. Only then propose ADR 0004/0005 outcomes. No winner is selected before that.

## December 7, 2026: architecture review, phase 1

Branch `docs/architecture-reevaluation`, from `main` at `234bf22a`. Docs only. No code, no
migration and no deployment.

### Done

- Assessed the three repositories and the open pull requests.
- Added the unified search research unchanged as
  [research/search/unified-search.md](search/unified-search.md). The engineering notes
  and the lyrics handoff attached with it are byte-identical to the copies already under
  `research/`, so no second copy was made.
- Wrote [ARCHITECTURE.md](../ARCHITECTURE.md), [ROADMAP.md](architecture-review-roadmap.md), seven records under
  [decisions/](../decisions/README.md) and the
  [search benchmark methodology](search/benchmark-methodology.md).

### Verified, and how

| Finding | How |
|---|---|
| The library is 340 tracks, all shared, 128 album artists, 206 albums, 4 accounts. No ISRCs, no CJK metadata, 17 tracks with non-ASCII metadata. | Read-only counts on production |
| No search extension is installed. `pg_trgm`, `unaccent`, `fuzzystrmatch`, `pgroonga` and `rum` are available. | Same query |
| No server-side search exists. Both clients match a downloaded listing in memory. | `crates/musicat/src/client.rs`, Desktop `musicatSearch.ts`, `supabase/schema.sql` |
| The native provider matches the whole query against one field at a time, so a query that names artist and title together should return nothing. | Code reading. Not run. |
| Sonora's search asks one provider at a time, with a 250 ms debounce, cancellation and partial results. | `crates/state/src/search.rs` |
| There is no SoundCloud provider here. Upstream has an unmerged `feat/soundcloud`. | `crates/`, `git branch -r` |
| #5 and #6 are open with green checks. #6 is stacked on #5. | `gh pr view` |
| `musicat-search` exists only as a local branch at the welcome branch's tip, with no search commit. | `git worktree list`, `git ls-remote` |
| This PC has no Docker, no WSL distribution, no Meilisearch and no Typesense. A local PostgreSQL 17.12 with `pg_trgm` and `unaccent` exists in the lyrics prototype. | Command lookup |

### Found along the way

- `main` and `upstream-sync` have diverged: `main` gained 11 docs commits after #5 was opened,
  and both sides changed `AGENTS.md`. #5 reports its mergeability as unknown.
- `musicat-agent-guidelines` (`61ca08aa`) is pushed and has no pull request. It rewrites
  `AGENTS.md` for Musicat and will overlap with the sections `main` added.
- Musicat Desktop has 32 commits on `lyrics-native-timing` that are not on its GitHub `main`,
  including the library-first search. They exist only on the owner's PC.
- The roadmap's Electron, Tauri and native comparison was never run
  ([0003](../decisions/0003-native-client-on-sonora.md)).

### Blockers for phase 2

1. **A Linux environment.** Typesense has no Windows build. A fair comparison runs all three
   engines on one kernel, which means installing a WSL distribution on the owner's PC.
2. **Use of the real library's metadata.** The benchmark needs the 340 titles, artists and
   albums as a local, uncommitted export. Committed results would carry counts only.
3. **The library size to decide for.** The decision rule compares candidates at the size
   expected in two years. At 340 tracks every candidate is likely to be fast.
4. **The decision thresholds.** The methodology proposes 5 points of NDCG@10 and 150 ms to the
   first library result. They are fixed before the first run.

### Next

With those four answered: build the harness in its own folder outside this workspace, freeze the
query set, run, and write `research/search/benchmark-results.md`. Then replace record 0004 with
an accepted one.
