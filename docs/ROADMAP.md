# Musicat roadmap

The goals, the priorities and what "done" means for each. Status describes musicat-native `main`
at `566a5955` and music-app `main` after #14. Pull request and deployment state changes often, so
check GitHub and music-app's [`docs/DEPLOYMENT.md`][deploy] before acting on it.

Two repositories are involved. Pull requests are always named with their repository, because both
number from 1:

- **musicat-native** (this repository): the native client, built on Sonora.
- **music-app** (private): the shared Supabase backend every Musicat client uses, and the legacy
  Tauri desktop client.

## Goal

Make the native client a tested daily music player. Review open pull requests, fix security and
correctness blockers, validate builds, and merge in dependency order, each merge with the owner's
approval. Keep research and scope from growing unless a concrete blocker needs it.

## Approvals

Merging a pull request, deploying, applying a production migration, changing a production setting
and turning on an optional production job (such as the artist library pass) each need the owner's
explicit approval. Reviewing, rebasing, resolving routine conflicts, updating documentation and
running checks do not need a new approval on their own. Signed-in testing and screenshots depend on
what the environment and the available accounts allow.

## Priorities

| # | Work | Done when | Status |
|---|---|---|---|
| 1 | [Runtime evidence gaps](#runtime-evidence-gaps) of merged work | Each gap below run in a test profile, or accepted by the owner | Open |
| 2 | Open native pull requests | Each reviewed, its required `ci passed` check green on its latest head, screenshots for visible changes, merged with approval | See [open pull requests](https://github.com/vincentt-cmd/musicat-native/pulls) |
| 3 | A release that carries the merged Musicat work | Built, installed and checked against the [stable baseline](product/baseline.md) | Everything below is under `[Unreleased]` in [CHANGELOG.md](../CHANGELOG.md) |
| 4 | Items deferred at the [stable baseline](product/baseline.md#deferred) | Closed by a later pull request, or still listed there | Unchanged unless a later pull request closed them |

## Current status

### Artist profiles

Musicat owns each artist: a stable profile UUID with outside ids, song credits, sourced facts and
reversible owner corrections.

- Free sources only: MusicBrainz, then a Wikidata item that links back to the same MusicBrainz id,
  then English Wikipedia and Commons images. Each fact keeps its source and licence. No Apple Music
  or Last.fm enrichment.
- A shared name never establishes identity. Automatic linking needs clear song, ISRC or YouTube
  channel evidence weighed against every same-named rival; anything unclear goes to the owner as
  candidates, and owner decisions prevail. The exact rules live in music-app's
  `supabase/functions/artists/match.ts`.
- What leaves the app and the server is in [PRIVACY.md](PRIVACY.md) and the
  [outbound audit](product/outbound-audit.md).

| Part | State | Evidence |
|---|---|---|
| Backend | music-app [#11](https://github.com/vincentt-cmd/music-app/pull/11) merged as `45ce6ba`; runbook [#12](https://github.com/vincentt-cmd/music-app/pull/12) merged. Deployed December 9 (v1 from `2fe2071`, then v2 from `45ce6ba` with `artist_guess` on); library pass on since 06:49 UTC that day. YouTube Music matching ([#13](https://github.com/vincentt-cmd/music-app/pull/13)) followed on December 10 | [`DEPLOYMENT.md`][deploy] lists live versions, settings and rollback; [first deployment](https://github.com/vincentt-cmd/music-app/pull/11#issuecomment-7541435160), [library pass](https://github.com/vincentt-cmd/music-app/pull/11#issuecomment-7542967605), [v2](https://github.com/vincentt-cmd/music-app/pull/11#issuecomment-7544315915) |
| Native client | musicat-native [#52](https://github.com/vincentt-cmd/musicat-native/pull/52) merged December 10: profile pages, best-guess note, linked YouTube Music page, owner linking of a YouTube Music page, per-account disk cache with a daily refresh, credits behind a toggle. Not in a release | Screenshots and capture conditions in #52 and its comments |

Do not reapply the artist migrations or the superseded pre-deployment patch; music-app's
`docs/DEPLOYMENT.md` says why. Stopping the library pass is `artist_library_pass(false)`, with
owner approval.

Not built:

- An owner review UI for candidates, overrides and rejections. Today these go through the backend.
- Hover prefetch of artist profiles.

### Shared songs and offline playback

Owner decisions of December 9, 2026: every Musicat song is shared with signed-in listeners, and
Musicat songs are kept on the computer. These replaced the December 7 proposal in backlog items 33
and 34.

| Part | State | Evidence |
|---|---|---|
| Every song shared, backend | music-app [#14](https://github.com/vincentt-cmd/music-app/pull/14) merged. Its migrations share every song, default `tracks.shared` to true, and keep it true on insert and update for older clients. Playlist privacy (`playlists.shared`) is separate and unchanged. The record says they were applied on December 10 with `media` v21 | [`DEPLOYMENT.md`, Duplicates and shared songs](https://github.com/vincentt-cmd/music-app/blob/main/docs/DEPLOYMENT.md#duplicates-and-shared-songs) and its [#14 record](https://github.com/vincentt-cmd/music-app/pull/14#issuecomment-7576486940) |
| Every upload shared, client | musicat-native [#63](https://github.com/vincentt-cmd/musicat-native/pull/63) merged: uploads send `shared: true` and the private-songs setting is gone | #63 screenshots, owner test account in Windows Sandbox |
| Audio cache and downloads | musicat-native [#64](https://github.com/vincentt-cmd/musicat-native/pull/64) merged: a song that played whole is kept in an encrypted, account-scoped vault and plays offline with no per-play check; songs, albums and playlists download as independent pins; sign-out clears the account's cache, not its downloads | #64 screenshots and offline captures, listener test account in Windows Sandbox |
| Home and playlists from what they showed last | musicat-native [#62](https://github.com/vincentt-cmd/musicat-native/pull/62) merged: shown at once on revisit, after restart and offline (read only) | [#62 captures](https://github.com/vincentt-cmd/musicat-native/pull/62#issuecomment-7563150965) |

## Runtime evidence gaps

What the merged work has not yet shown in a running app:

- **Signed-in artist profile flow end to end** against production: no user token was available for
  v1 or v2. The database side was checked as owner and listener, v2 read-only and signed out
  ([first deployment record](https://github.com/vincentt-cmd/music-app/pull/11#issuecomment-7541435160)).
- **Audio cache paths not run live** ([#64 record](https://github.com/vincentt-cmd/musicat-native/pull/64#issuecomment-7564854835)):
  sign-out purge and its late-write fence, eviction, a downloaded playlist following edits, and
  letting go or refreshing a song the server no longer serves or replaced. CodeRabbit's reviews on
  #64 also raised inferred edge cases around removing a download and sign-out cleanup; whether each
  was resolved before merge was not rechecked here.
- **Sign-out clearing of the artist profile cache** (#52) rests on a unit test
  ([#52 record](https://github.com/vincentt-cmd/musicat-native/pull/52#issuecomment-7561213573)).
- **Older clients writing `shared = false`** were checked only on a throwaway database; no
  production test write was made ([`DEPLOYMENT.md`][deploy]).
- **Installed builds**: none of the above has been checked in an installed release build.
- **Original title and right-click symptom** from the artist profile work: not reproduced.

## History

Earlier plans are kept as dated evidence, not as current tasks:

- [Stable baseline](product/baseline.md): the installer and production backend as of December 7–8.
- [December 6 roadmap draft](research/product-roadmap.md), listed in the
  [research index](research/README.md).
- The December 7 documentation pull requests, merged December 9 after being reconciled so none
  forms a second roadmap: musicat-native [#8](https://github.com/vincentt-cmd/musicat-native/pull/8)
  and [#13](https://github.com/vincentt-cmd/musicat-native/pull/13) (architecture review, decision
  records, search benchmark; its roadmap and progress log are archived as
  [architecture-review-roadmap.md](research/architecture-review-roadmap.md) and
  [architecture-review-progress.md](research/architecture-review-progress.md)),
  [#10](https://github.com/vincentt-cmd/musicat-native/pull/10) and
  [#14](https://github.com/vincentt-cmd/musicat-native/pull/14) (the [product docs](product/README.md)),
  [#7](https://github.com/vincentt-cmd/musicat-native/pull/7) (local TTML lyrics verification) and
  [#19](https://github.com/vincentt-cmd/musicat-native/pull/19) (the Studio upload reference). Their
  unbuilt backlog stays a source for later work; an item that is picked up moves into this file.

[deploy]: https://github.com/vincentt-cmd/music-app/blob/main/docs/DEPLOYMENT.md
