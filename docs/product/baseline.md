# Stable baseline: daily use and the friends rollout

Recorded 2026-12-07. This is the baseline to keep while Musicat moves into daily use and a controlled friends rollout. Change it only for a genuine issue.

## Windows installer (private distribution candidate)

| | |
|---|---|
| File | `Musicat-Setup-0.52.0-61ed5932-x64.exe` (kept privately, not published) |
| SHA-256 | `9d3cecb36c667ee8d23c7e5fff9603066a83ca453342f634bfba4b8a82d61160` |
| Source | `main` at `61ed59321bc6689fff8802016277b55458533516` (#25 consolidation and #26 installer identity). `main` has since gained only `packaging/windows/README.md` (#27), so the product code is unchanged. |
| Installed `musicat.exe` SHA-256 | `af73722e48fab5eebff8123a9a051fb272c9dd999368244eb4468c07abc929a4` |
| Built with | `MUSICAT_SUPABASE_URL` and the project's publishable key compiled in. It contains no secret key, database or account credentials. Build steps: [`packaging/windows/README.md` at `a448f00e`](https://github.com/vincentt-cmd/musicat-native/blob/a448f00e983db7612b3af6860e58491db9b7bb43/packaging/windows/README.md). |
| Identity | Inno Setup AppId `{09F98ABF-8F26-4FE0-8FF1-5CA4AEA65702}` (permanent), "Musicat", `musicat.exe`, `%LOCALAPPDATA%\Programs\Musicat`. Separate from Sonora and Musicat Desktop. |
| Data | `%APPDATA%\musicat-prototype` and `%LOCALAPPDATA%\musicat-prototype`. Uninstalling keeps them. |
| Updates | The in-app updater is switched off at compile time. A new version means a new installer, shared by hand. |

### Validation
- Install and uninstall next to an installed, running Sonora: Sonora's files, registry values and uninstall entry were unchanged.
- No collision with Musicat Desktop.
- A fresh install with no saved data and no environment variables reached Musicat and signed in.
- An existing saved session restored. Home, search, playback and lyrics worked.
- Studio is shown only to the owner role, by design.
- CI on #25 and #26 was green.

## Production backend (Supabase project `wtigwkhdtrltuvcqoegw`)

- **Last migration:** `column_update_guards`, version `20261208015350`, deployed and verified 2026-12-08. Signed-in users may update only `read_at` on `messages` and `inbox`, and only `playlist_id`, `track_id` and `position` on `playlist_tracks`. Anonymous users may update none of these. The trigger `playlist_tracks_keep_identity` is enabled.
- **Backend repository:** `music-app` `main` is `2281ab9` (#8 backend checks, #9 access-rule tests, #10 column guards).
- **Backend validation:** `npm run check:backend`, run locally (see music-app `AGENTS.md`). GitHub Actions minutes for music-app are exhausted, and a run that didn't start doesn't count as a pass.
- **Edge functions:** unchanged by this work. Media function v20 is from `eb3ce87`.

## Since this baseline

On December 9, 2026 (UTC) the artist-profile backend from music-app #11 was deployed to production: first two migrations newer than the one above and the `artists` Edge Function from the unmerged branch, then, after music-app #11 merged as `45ce6ba`, two more migrations and the function redeployed from that commit as v2. The native side, musicat-native #52, is unmerged, so the installer above does not include it. Status, evidence gaps and next steps are in the [roadmap](../ROADMAP.md#artist-profiles).

## Deferred

- Code signing (SmartScreen warns on install) and a Musicat icon for the installer.
- The duplicate `settings-group-library` entry in `assets/i18n/en-US/settings.ftl`, which logs a warning on launch but changes nothing on screen.
- Owner Studio access in the installed build: not yet exercised with the owner account.
- Client and backend contract validation, failure simulation, privacy and storage docs, and installer and release automation (CI's `MUSICAT_INSTALLER` stays off until it gets the build-time values).
- Open documentation PRs #7, #8, #10, #13, #14 and #19. CI PRs #21 (CodeRabbit config) and #22 (the "ci passed" check, needed before branch rulesets).
- music-app PRs #5 (track removals privacy) and #6 (duplicates hide): their migrations carry older timestamps than the deployed one.
- A playlist owner can still delete an entry and re-add it under any `added_by` in their own playlist (cosmetic, own data only).
