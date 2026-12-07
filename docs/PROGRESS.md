# Musicat progress log

The newest entry is first. Each entry says what was done, what was verified and how, and what
is open, so that work can resume from this file without the conversation that produced it.
Append a new entry; do not rewrite an old one.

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
