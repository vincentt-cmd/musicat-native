# Musicat progress log

The newest entry is first. Each entry says what was done, what was verified and how, and what
is open, so that work can resume from this file without the conversation that produced it.
Append a new entry; do not rewrite an old one.

## December 7, 2026: owner decisions on the reconciliation; two questions answered from code

The owner approved the reconciliation's approach: Sonora's implementation takes precedence over
the research's assumptions. Decisions and directions are in
[reconciliation section 8](research/architecture-reconciliation.md#8-owner-decisions-and-follow-up-findings-december-7)
and the [roadmap](ROADMAP.md#investigations-approved-december-7).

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
- Wrote [research/architecture-reconciliation.md](research/architecture-reconciliation.md):
  each direction as in force, proposed or experiment; conflicts with records 0006–0009; missing
  dependencies; what to leave out; owner decisions.
- Added a long-term track table to the [roadmap](ROADMAP.md#long-term-engineering-direction-proposed)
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
| The synthesis's early search numbers match the preserved T1 results | [benchmark-results](research/search/benchmark-results.md) |
| PR states: #5 and #6 open, checks green; #9 and #11 draft, stacked on #5 | `gh pr view` |

### Open

- Owner decisions listed in the reconciliation, section 6, including re-confirming YouTube Music
  search on by default and Desktop's silent stand-in.
- Not checked: whether kept tracks are separated per account; whether the engine's position
  accounts for output latency; whether PowerSync has a supported Rust client.

## December 7, 2026: four decision gates; blind review tool ready

- The owner asked for internal search, local-first sync, recording identity and federated search
  to be separate decision gates that do not block each other. They are now gates A–D in
  [ROADMAP](ROADMAP.md#decision-gates), with records 0004, 0008 (new), 0009 (new) and 0005. Each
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
  [benchmark-results](research/search/benchmark-results.md).
- Owner's supplementary requests of December 7 turned into plans, none run yet:
  [validation plan](research/search/validation-plan.md) (label audit, human set, recording
  identity), [sync lifecycle and pagination](research/search/sync-lifecycle-plan.md),
  [federated benchmark design](research/search/federated-search-benchmark.md),
  [limitations](research/search/limitations.md).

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
  [research/search/unified-search.md](research/search/unified-search.md). The engineering notes
  and the lyrics handoff attached with it are byte-identical to the copies already under
  `research/`, so no second copy was made.
- Wrote [ARCHITECTURE.md](ARCHITECTURE.md), [ROADMAP.md](ROADMAP.md), seven records under
  [decisions/](decisions/README.md) and the
  [search benchmark methodology](research/search/benchmark-methodology.md).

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
  ([0003](decisions/0003-native-client-on-sonora.md)).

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
