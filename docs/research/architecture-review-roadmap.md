# Musicat roadmap

> **Archived December 9, 2026.** This is the December 7 roadmap of the architecture review,
> first added as `docs/ROADMAP.md` in musicat-native #8 and moved here, unchanged apart from relative links, below this note so
> that only one roadmap is current. The current goals, priorities and done criteria are in
> [docs/ROADMAP.md](../ROADMAP.md) (added by musicat-native #60). The "Native client" and
> "Backend and release" rows below describe pull requests and deployments as they stood on
> December 7; many have since merged, closed or changed, so check GitHub. What stays open as
> research, not as a scheduled task: the four decision gates and records 0004, 0005, 0008 and 0009
> (still Proposed), the comparisons still owed, and the paused search benchmark (see the
> [progress log](architecture-review-progress.md)). If any of them is picked up, it moves into
> the current roadmap rather than being tracked here.

Updated December 7, 2026. The order of work and what each step waits for. What has actually
happened is in [PROGRESS.md](architecture-review-progress.md). The December 6 draft is kept in
[research/product-roadmap.md](product-roadmap.md) as history.

## Native client

| Step | What | Status | Waits for |
|---|---|---|---|
| 1 | Merge Sonora `main` at `6961ec50` (#5) | Open, checks green | Review. `main` has 11 docs commits the branch lacks, and both changed `AGENTS.md`. |
| 2 | Welcome screen with sign-in and invite sign-up (#6) | Open, checks green, stacked on #5 | Step 1 |
| 3 | Unified search | Paused for the architecture review | Gates A and D below (0004, 0005) |
| 4 | Feature gap against Desktop: requests, inbox, owner tools, Listen Together | Not started | A list of what friends need first |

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

## Comparisons still owed

- Electron, Tauri and native on one machine: cold start, idle memory, first audio, fullscreen
  lyrics CPU, seek and transitions ([0003](../decisions/0003-native-client-on-sonora.md)).
- Lyrics providers on the album and edit pairs, checked by ear
  ([research/lyrics/prototype-handoff.md](lyrics/prototype-handoff.md)).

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
