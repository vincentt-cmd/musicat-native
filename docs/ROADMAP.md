# Musicat roadmap

Updated December 9, 2026 (UTC). This file holds the goals, the priorities and what "done" means for
each. Pull request and deployment state changes often, so the status column only says where things
stood on that date and links to the record that holds the detail. Check GitHub before acting on it.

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

| # | Work | Done when | Status on December 9, 2026 |
|---|---|---|---|
| 1 | [Artist profiles](#artist-profiles) | Backend merged so music-app `main` matches production; native client merged; the signed-in flow run end to end; actual-app screenshots attached, or the gap accepted by the owner at merge | Backend merged ([music-app #11](https://github.com/vincentt-cmd/music-app/pull/11), `45ce6ba`) and deployed from it; native client a draft ([musicat-native #52](https://github.com/vincentt-cmd/musicat-native/pull/52)), not merged |
| 2 | Other open native pull requests | Each reviewed, its required `ci passed` check green on its latest head, screenshots for visible changes, merged with approval | See [open pull requests](https://github.com/vincentt-cmd/musicat-native/pulls) |
| 3 | [Musicat audio cache and shared songs](#musicat-audio-cache-and-shared-songs) | Native and backend pull requests merged in order, the backend migrations applied with owner approval, sign-out purge checked in a test profile | All drafts, none merged or deployed |
| 4 | Items deferred at the [stable baseline](product/baseline.md#deferred) | Closed by a later pull request, or still listed there | Unchanged unless a later pull request closed them |

## Artist profiles

Musicat owns each artist: a stable profile UUID with outside ids, song credits, sourced facts and
reversible owner corrections.

### Scope

- Free sources only: MusicBrainz, then a Wikidata item that links back to the same MusicBrainz id,
  then English Wikipedia and Commons images. Each fact keeps its source and licence. No Apple Music
  or Last.fm enrichment.
- A shared name never establishes identity. Automatic linking needs clear song, ISRC or YouTube
  channel evidence weighed against every same-named rival; anything unclear goes to the owner as
  candidates, and owner decisions prevail. The exact rules live in music-app #11's
  `supabase/functions/artists/match.ts`.
- A private song takes part only when outside lookup is allowed for it (shared OR
  `allow_external_lookup`), on every enrichment path. What leaves the app and the server is
  described in [PRIVACY.md](PRIVACY.md) and the [outbound audit](product/outbound-audit.md); the
  versions that cover artist profiles are in musicat-native #52 until it merges.

### Status

| Part | State on December 9, 2026 | Evidence | Next action |
|---|---|---|---|
| Backend (music-app #11) | **Merged** as `45ce6ba` with owner approval. First deployed from `2fe2071` (v1); after the merge, the tentative-match and job-progress migrations were applied and the `artists` function redeployed from `45ce6ba` as v2, with `artist_guess` on. Library pass on since 06:49 UTC, with owner approval | [First deployment record](https://github.com/vincentt-cmd/music-app/pull/11#issuecomment-7541435160), [library pass record](https://github.com/vincentt-cmd/music-app/pull/11#issuecomment-7542967605), [merge and v2 deployment record](https://github.com/vincentt-cmd/music-app/pull/11#issuecomment-7544315915); runbook update in music-app [#12](https://github.com/vincentt-cmd/music-app/pull/12), unmerged | Review and merge music-app #12 with owner approval |
| Native client (musicat-native #52) | Draft, **not merged**, in no release; head `3d314c54`, mergeable; installed builds not checked. Besides the best-guess label on the About card and dialog, it now shows a linked YouTube Music artist page beside the Musicat profile (biography, picture, popular songs), moves a YouTube credit to the Musicat profile page once the profile names it, routes Musicat artists by profile id, keeps read profiles on disk per account with a daily background refresh, lets the library owner link a YouTube Music page, and keeps source credits behind a credits toggle | Its pull request description; `ci passed` green on `3d314c54` (hosted, checked December 9) | Review and merge with owner approval |
| Signed-in end to end | **Not run**: no user token was available, for v1 or v2 | Database side checked as owner and listener (first deployment record); v2 checked read-only and signed out | Run once a token is available |
| Screenshots | Before and after captures attached to #52 for the YouTube Music artist page, the best-guess note and the credits toggle; their conditions are in its comments | #52 description | Review them with the pull request |
| Original title and right-click symptom | Not reproduced | None | Reproduce or close |

The backend's operational detail (live migration versions, settings, how to stop enrichment and
roll back) is in music-app's `AGENTS.md` and `docs/DEPLOYMENT.md`, on music-app `main` since #11
merged. The v2 live versions and its rollback are recorded in music-app #12 until it merges, and in
the merge and v2 deployment record. Do not reapply the artist migrations or the superseded
pre-deployment patch; that file says why.

### Not built

- Owner review UI for candidates, overrides and rejections. Today these go through the backend.
- Hover prefetch of artist profiles.

### Optional

- The library pass (`artist_library_pass(true)`), which enriches artists nobody has opened, was
  turned on at 06:49 UTC on December 9 with owner approval. Stopping it is
  `artist_library_pass(false)`; see the library pass record.

## Musicat audio cache and shared songs

Owner decisions of December 9, 2026: every Musicat upload is shared with signed-in listeners, and
Musicat songs are kept on the computer. A song that played whole is cached from the bytes that
streamed and plays offline afterwards, with no lease and no per-play check; songs, albums and
playlists download as independent pins; storage is scoped to the account and cleared at sign-out.
These replace the December 7 proposal in musicat-native #14's backlog items 33 and 34.

| Part | State on December 9, 2026 | Next action |
|---|---|---|
| Audio cache and downloads ([musicat-native #64](https://github.com/vincentt-cmd/musicat-native/pull/64)) | Draft, **not merged**, head `548c33cd`. Sign-out purge, eviction and the refresh of a replaced download not run on a live account | Review; check sign-out in a test profile; merge with owner approval |
| Share every upload in the client ([musicat-native #63](https://github.com/vincentt-cmd/musicat-native/pull/63)) | Draft, **not merged**, head `0ac5cc40`. The owner's upload settings screenshot is blocked: it needs an owner account | Review; merge with owner approval alongside music-app #14 |
| Share every song in the backend ([music-app #14](https://github.com/vincentt-cmd/music-app/pull/14)) | Draft, **not merged, not applied**: migrations `20261213000000` and `20261213010000` exist only on the branch | Review; merge and apply with owner approval |
| Home and playlists from what they showed last ([musicat-native #62](https://github.com/vincentt-cmd/musicat-native/pull/62)) | Draft, **not merged**, head `bc72dc3a` | Review; merge with owner approval |

## History

Earlier plans are kept as dated evidence, not as current tasks:

- [Stable baseline](product/baseline.md): the installer and production backend as of December 7–8.
- [December 6 roadmap draft](research/product-roadmap.md), listed in the
  [research index](research/README.md).
- Unmerged December 7 documentation pull requests, reconciled on December 9 so that none of them
  forms a second roadmap. Each now dates its status pages and points here; their research and
  unbuilt backlog stay as a source for later work, and an item that is picked up moves into this
  file:
  - musicat-native [#8](https://github.com/vincentt-cmd/musicat-native/pull/8), with
    [#13](https://github.com/vincentt-cmd/musicat-native/pull/13) stacked on it: architecture
    overview, decision records 0001–0009 (0004, 0005, 0008 and 0009 still Proposed), the search
    benchmark, and the December 7 long-term research with its reconciliation. Their roadmap and
    progress log move to `docs/research/architecture-review-roadmap.md` and
    `architecture-review-progress.md`.
  - musicat-native [#10](https://github.com/vincentt-cmd/musicat-native/pull/10), with
    [#14](https://github.com/vincentt-cmd/musicat-native/pull/14) stacked on it: the product
    assessment and ranked backlog in `docs/product/`, and the Musicat audio cache and downloads,
    rewritten on December 9 to the accepted decisions and built in #64 (not merged).
  - musicat-native [#7](https://github.com/vincentt-cmd/musicat-native/pull/7): the December 7
    local verification of saved TTML lyrics. musicat-native
    [#19](https://github.com/vincentt-cmd/musicat-native/pull/19): the Studio upload reference the
    uploader in #20 and #29 was built from.
