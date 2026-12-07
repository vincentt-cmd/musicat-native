# Musicat roadmap

Updated December 7, 2026. The order of work and what each step waits for. What has actually
happened is in [PROGRESS.md](PROGRESS.md). The December 6 draft is kept in
[research/product-roadmap.md](research/product-roadmap.md) as history.

## Native client

| Step | What | Status | Waits for |
|---|---|---|---|
| 1 | Merge Sonora `main` at `6961ec50` (#5) | Open, checks green | Review. `main` has 11 docs commits the branch lacks, and both changed `AGENTS.md`. |
| 2 | Welcome screen with sign-in and invite sign-up (#6) | Open, checks green, stacked on #5 | Step 1 |
| 3 | Unified search | Paused for the architecture review | Decisions 0004 and 0005 |
| 4 | Feature gap against Desktop: requests, inbox, owner tools, Listen Together | Not started | A list of what friends need first |

## Architecture review (in progress)

| Phase | What | Status |
|---|---|---|
| 1 | Assess repositories, preserve research, write architecture, roadmap, progress and decision records | Done December 7, 2026 |
| 2 | Library search benchmark: in-client, PostgreSQL, Meilisearch, Typesense | Designed, not started. See [the methodology](research/search/benchmark-methodology.md). |
| 3 | Accept or reject each proposal in [decisions/](decisions/README.md) from the evidence | After phase 2 |

Phase 2 needs four things from the owner before it starts. They are listed under Blockers in
[PROGRESS.md](PROGRESS.md).

## Comparisons still owed

- Electron, Tauri and native on one machine: cold start, idle memory, first audio, fullscreen
  lyrics CPU, seek and transitions ([0003](decisions/0003-native-client-on-sonora.md)).
- Lyrics providers on the album and edit pairs, checked by ear
  ([research/lyrics/prototype-handoff.md](research/lyrics/prototype-handoff.md)).

## Backend and release

- Deploy or drop `music-app` `lyrics-candidates` (`cc618b8`): pending, ready and none in the
  lyrics response. The native client's pending-lyrics rechecks depend on it.
- Verify whether the mixed-source playlists migration and the updated backup function are live.
- The friends release stays paused. Open checks: one real invite redemption from a packaged
  build, the packaged build launched, and the stage 6 follow-up tests.

## Not planned

- Deploying a search engine, a Fastify service or standalone workers before their records are
  accepted.
- Merging recordings across providers by title and artist.
