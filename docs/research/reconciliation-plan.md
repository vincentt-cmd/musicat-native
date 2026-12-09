# Branch reconciliation plan

December 7, 2026, about 03:00 Pacific. A plan, not yet carried out. Every step adds commits or
opens pull requests. Nothing is force-pushed, rebased onto a published branch, reset or deleted.
Each step names the owner decision it needs.

## State found (read-only checks)

### musicat-native

| Ref | Tip | Relation |
|---|---|---|
| `main` | `234bf22a` | v0.52.0 fork + CI + 11 commits not on `upstream-sync`: one Dependabot config change and ten docs commits that add `docs/research/`, `CLAUDE.md` and two `AGENTS.md` sections |
| `upstream-sync` (#5) | `a079e497` | Merge of Sonora `main` at `6961ec50`, plus a launch-at-login isolation fix. Branched before `main`'s docs commits. |
| `musicat-welcome` (#6) | `f1bf42a4` | Stacked on #5. Adds its own `CLAUDE.md` containing only `@AGENTS.md`. |
| `musicat-agent-guidelines` | `61ca08aa` | Stacked on #5. Rewrites `AGENTS.md` for Musicat. No pull request. |
| `docs/architecture-reevaluation` (#8) | from `main` | Docs only. Adds one `AGENTS.md` section. |
| `musicat-search` (local) | `77187fe3` | Four commits from about 02:49 on December 7, on no remote, made by another session that is still working: a multi-field match fix, sectioned unified search, "another version", a changelog entry. Built on `musicat-welcome`. |
| `refs/backup/main-with-trailers`, `refs/backup/ci-bootstrap-with-trailers` | `1c048555`, `cb736f7d` | Local only. The tips from before the trailer rewrite. Keep. |

Trial merges (`git merge-tree`, no ref changed):

| Merge | Result |
|---|---|
| `upstream-sync` into `main` | Clean. Both `AGENTS.md` edits combine automatically. |
| `musicat-welcome` into `main` | One conflict: `CLAUDE.md`, added on both sides |
| `docs/architecture-reevaluation` with `upstream-sync` | Clean |
| `musicat-agent-guidelines` into `main` | `AGENTS.md` conflicts |

### Musicat Desktop

| Ref | Relation |
|---|---|
| `lyrics-native-timing` (checked out) | 32 commits on no remote, including Musicat Home, library-first search and the lyrics v2 work. Untracked: `node-version.txt`, `probe-anon.txt`, `probe-outsider.txt`. |
| `musicat-branding` | An ancestor of `lyrics-native-timing`. It tracks `upstream/musicat-branding` and is 59 ahead. The `upstream` remote is `tryliner/desktop`, with pushing disabled. |
| `musicat/main` | `7908351`. Contained in `lyrics-native-timing`. |

The 32 commits exist only on the owner's PC.

## Plan

### Step 1. Preserve the Desktop work (needs: owner's yes to push)

Push `lyrics-native-timing` to `vincentt-cmd/musicat-desktop` under its own name. This creates a
branch and changes nothing that exists:

```sh
git push musicat lyrics-native-timing:lyrics-native-timing
```

Leave the three untracked probe files out. Until the push happens, a local bundle is a fallback:
`git bundle create ../musicat-desktop-2026-12-07.bundle --all`.

### Step 2. Bring `main`'s docs into the sync branch, by merge (needs: none beyond review)

On `upstream-sync`, merge `origin/main` with an ordinary merge commit and push it normally. The
trial merge is clean. #5 then contains the docs, so merging #5 later cannot drop them, and #6
inherits them.

### Step 3. Resolve `CLAUDE.md` on the welcome branch (needs: none)

Merge the updated `upstream-sync` into `musicat-welcome`. In `CLAUDE.md`, keep `main`'s version:
it already begins with `@AGENTS.md` and adds the lyrics pointer. Push normally.

### Step 4. Settle `AGENTS.md` once (needs: owner's choice of wording)

Three edits to `AGENTS.md` are in flight: `main`'s two research sections, #8's architecture
section, and `musicat-agent-guidelines`' full rewrite. Proposed order:

1. Merge #8 into `main` after review, then merge `main` into `upstream-sync` again as in step 2.
2. Open a pull request for `musicat-agent-guidelines`, retargeted onto the updated
   `upstream-sync`, resolving the conflict by keeping its Musicat product rules and appending
   `main`'s three Musicat sections unchanged at the end.
3. Merge it before #6, so the welcome branch is reviewed against the final rules.

### Step 5. Merge order (needs: owner's approval of each merge)

#8 (docs) → #5 (sync, with docs merged in) → guidelines PR → #6 (welcome). Each is merged on
GitHub with a merge commit, never squashed, so upstream history and the docs history both
survive. After #5 merges, later Sonora syncs keep the same merge-only pattern.

### Step 6. The search branch (needs: the other session and the owner)

`musicat-search` is live work in another session and is not touched by this plan. Once the
search benchmark reports, its commits are either pushed as a pull request stacked on #6, or held
and changed to fit [ADR 0004](../decisions/0004-library-search-engine.md) and
[ADR 0005](../decisions/0005-unified-search-across-providers.md). Its multi-field fix is measured
in the benchmark as candidate A0f.

## What this plan never does

- `push --force` or `--force-with-lease`, `reset --hard` on a shared branch, or a rebase of a
  published branch.
- Delete a branch, a backup ref, a worktree or an untracked file.
- Merge anything into `main` without the owner's approval.
