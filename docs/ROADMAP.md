# Musicat roadmap

Updated December 9, 2026 (UTC). This is the current roadmap for the native client: what is done,
what is open, and what each open step waits for. It records the state of pull requests and
deployments at that date. Check GitHub and the linked records before acting on it.

Related documents:

- [Stable baseline](product/baseline.md): the installer and production backend as of
  December 7–8, 2026, and what was deferred then.
- [Research index](research/README.md): dated research snapshots. The
  [December 6 roadmap draft](research/product-roadmap.md) is kept there as history.
- Earlier roadmap and progress drafts in the unmerged documentation pull requests
  [#10](https://github.com/vincentt-cmd/musicat-native/pull/10) (`docs/product/progress.md`,
  `backlog.md`) and [#13](https://github.com/vincentt-cmd/musicat-native/pull/13)
  (`docs/ROADMAP.md`, `docs/PROGRESS.md`) date from December 7 and are about 230 commits behind
  `main`. They were not brought forward: their native-client rows describe pull requests that
  have since merged or closed. If either is merged later, its still-relevant items belong in this
  file rather than in a second roadmap.

## Approvals

Merging a pull request, deploying, applying a production migration and turning on an optional
production job (such as the artist library pass) each need the owner's explicit approval.
Reviewing, rebasing, resolving routine conflicts, updating documentation and running checks do
not need a new approval on their own. Signed-in testing and screenshots depend on what the
environment and the available accounts allow.

## Artist profiles

Musicat owns each artist: a stable profile UUID with outside ids, song credits, sourced facts
and reversible owner corrections. The backend is deployed; the native client is not merged.

| Part | Where | State on December 9, 2026 |
|---|---|---|
| Backend: profiles, credits, enrichment queue, `artists` Edge Function, playlist artist ids | music-app [#11](https://github.com/vincentt-cmd/music-app/pull/11) | Draft, mergeable, **not merged**. Deployed to production from `2fe2071`; the head `2665f7d` adds docs only. |
| Deployment evidence | [Deployment record on #11](https://github.com/vincentt-cmd/music-app/pull/11#issuecomment-7541435160) | Migrations, function, settings, backfill, smoke checks and rollback. |
| Native: artist page, routing, playlist artist ids, privacy docs | musicat-native [#52](https://github.com/vincentt-cmd/musicat-native/pull/52) | Draft, **not merged**, conflicting with `main` in `CHANGELOG.md`. Head `a27f13c6`. Not in any release; whether an installed build contains it has not been checked. |

### Done

Backend (deployed, unmerged):

- Free sources only: MusicBrainz, then a Wikidata item that links back to the same MBID, then
  English Wikipedia and Commons images. Each fact keeps its source and licence.
- Stable artist UUIDs with source-id mappings; owner overrides and rejections are recorded and
  reversible.
- Automatic linking needs clear evidence, weighed against every same-named MusicBrainz artist:
  an exact ISRC or YouTube channel id; one song only that candidate has, with no album needed; a
  title other candidates share, told apart by the song's album or length; or, with no song
  evidence, at least two of the library's album titles. A name alone never links, ties go to the
  owner as candidates, and same-named artists stay separate (rules in #11's
  `supabase/functions/artists/match.ts`).
- Private songs take part only when outside lookup is allowed for them (shared OR
  `allow_external_lookup`). The same rule applies when an artist is opened, when the owner runs
  the work by hand and to the background pass. A consent preflight ran before backfill.
- Live state at deployment (from the record): `artists` function v1, `artist_enrichment =
  'opened'`, `artist_autolink = true`, library pass off, no `musicat-artists` cron; 563 artists,
  22,712 credits, 11,356 tracks, all shared. Two artists enriched, one waiting for owner review.
- Local `npm run check:backend` passed (reported on #11).

Native (#52, unmerged):

- The artist page opens at once and fills the profile and catalogue progressively, from a cache
  of read profiles that is cleared when the account changes.
- Musicat artists route by profile UUID. YouTube Music artist ids are kept through playlist save
  and reload.
- The page takes its title from the profile and falls back to the profile portrait.
- #52's `docs/PRIVACY.md` and `docs/product/outbound-audit.md` describe the server-side lookups.
  Those updates reach `main` only with #52.

### Remaining

1. Review #11 and merge it (owner approval), so music-app `main` matches what is deployed.
2. Rebase #52 onto `main` to clear the `CHANGELOG.md` conflict, then review it. Its required
   `ci passed` check has not reported, so it has to run on the rebased head. Merging needs owner
   approval.
3. Run the signed-in flow end to end: the profile endpoint through the function and the artist
   page in the app.
4. Capture actual-app screenshots for #52.

### Not built

- Owner review UI for candidates, overrides and rejections. Today these are handled through the
  backend.
- Hover prefetch of artist profiles.

### Optional

- Turn on the library pass (`artist_library_pass(true)`) to enrich artists nobody has opened.
  Needs owner approval. `artist_enrichment = 'off'` stops every outside lookup.

### Evidence gaps

- **Signed-in end to end:** not run, because no user token was available. The database side was
  checked as owner and as listener.
- **Screenshots:** none. The earlier blocker, an undeployed backend, is resolved. What is
  missing now is an isolated signed-in capture route.
- **Original symptom:** the artist title and right-click problem that started this work has not
  been reproduced.
- **Hosted CI:** on #11, "Edge functions and database" did not start because of GitHub billing.
  That is neither a pass nor a test failure; the local check above is the evidence. Native
  Actions run in this public repository and are separate from the private backend checks and
  from Supabase runtime jobs. CodeRabbit is advisory.

### Do not replay

- Live migration versions are `20261209051940` (`artist_profiles`) and `20261209052011`
  (`playlist_artist_ids`). The files in #11 are named `20261209000000` and `20261209010000`. Do
  not reapply them under the file names.
- The pre-deployment patch kept outside the repositories (`musicat-patches/artist-profiles`) is
  superseded by #11 at `2fe2071`; a `SUPERSEDED.md` there says so. Do not apply it.

## Other open work

Items deferred at the [stable baseline](product/baseline.md#deferred) still stand unless a later
pull request closed them. Open pull requests are listed at
<https://github.com/vincentt-cmd/musicat-native/pulls>.
