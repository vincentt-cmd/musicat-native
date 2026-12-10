# Product backlog

> **Dated December 7, 2026; reconciled December 9.** Not the current plan: goals, priorities and
> done criteria are in [docs/ROADMAP.md](../ROADMAP.md) ([musicat-native #60](https://github.com/vincentt-cmd/musicat-native/pull/60)). Kept because many P1,
> P2 and parked items below are not built; one that is picked up moves into the roadmap.
> GitHub state checked December 9, 2026: musicat-native #25 (merged December 8) consolidated the
> pull requests this page plans or tracks (#6, #9, #11, #12, #15, #16, #17, #18 and #20), and those
> originals were closed. Whether each backlog item is fully done was not rechecked item by item.
> Superseded since: the YouTube Music search switch (decision 3, item 3). Since musicat-native
> `2c7facfa` guest search is always on with no switch, and a saved `false` is ignored; what it sends
> is disclosed in [PRIVACY.md](../PRIVACY.md). Owner cloud uploads were built in musicat-native #20
> and #29.
>
> Changed by later owner decisions (December 9, 2026), all on unmerged pull requests: Musicat songs,
> albums and playlists download and play offline (musicat-native #64), so item 12 no longer hides
> offline and downloads for Musicat; every upload is shared with signed-in listeners
> (music-app #14, musicat-native #63); and artist pages show biographies from free sources and
> linked YouTube Music pages (musicat-native #52), unlike the "Bios" line under Not planned.

December 7, 2026. Ranked by what a listener notices and how much it costs them, not by how easy
it is. Evidence for each item is in the [assessment](assessment.md).

Size: **S** is a day or less, **M** a few days, **L** a week or more.
Status: **Broken**, **Incomplete**, **Missing** or **Wrong for Musicat**, as in the assessment.

## Owner decisions, December 7, 2026

- Sonora's updater is disabled entirely until Musicat has its own secure update infrastructure.
- Inherited Sonora services are off by default. Every remaining Sonora endpoint, telemetry call,
  link and integration is audited.
- YouTube Music search stays on by default, with a clear disclosure that queries leave Musicat
  and a toggle that persists.
- Private library metadata is never sent to an outside service without the listener's permission.
- Musicat is the sole product name across the native app and its distribution. Replace inherited
  Sonora branding in the interface, operating-system surfaces, installers and packages, release and
  support materials, and Discord presence. Keep upstream attribution and license notices in About,
  credits, and legal materials.
- Album, artist and shared-playlist hearts are hidden until they work.
- Actionable failure toasts stay until dismissed, resolved or no longer relevant.
- LRCLIB may become a lyrics fallback when Musicat has no suitable lyrics, subject to recording
  verification, privacy requirements and the lyrics research.
- Related fixes are grouped into reviewable pull requests rather than one per fix.
- Prioritize owner cloud uploads in Native before further search-ranking work. Reuse the
  existing Musicat cloud upload flow. Validate one FLAC album on a local or staging stack, then
  exercise interruption and resume before the roughly 9,000-file import.
- After P0: Home, a basic client-side radio over the existing library (no permanent
  recommendation architecture), queue management and saving queues, a Musicat account section,
  then Desktop parity.

## P0: before any friend runs a native build

A friend should never get Sonora installed over Musicat, never have their library's metadata sent
to a server nobody told them about, and never press a button that always fails.

| # | Item | Status | Size | Notes |
|---|---|---|---|---|
| 1 | Disable Sonora's updater entirely: no release checks, no update card, no update settings, until Musicat has its own secure update infrastructure | Wrong for Musicat | S | `state/src/updates/mod.rs:24`, defaults at `state/src/settings.rs:933-934`. An installed build would install Sonora silently. |
| 2 | Turn off Sonora's outbound services by default: official Sessions server, Discord cover upload, "Get Sonora" button, the install counter. Show the provider button only for https links. Audit every remaining Sonora endpoint, telemetry call and link | Wrong for Musicat | S | `listening/server.rs:10`, `artwork/src/lib.rs:28`, `discord/mod.rs:826-844`, `usage.rs:10`. |
| 3 | Keep YouTube Music search on by default, disclose that queries go to YouTube Music, and add a persistent switch. Rewrite `docs/PRIVACY.md` for Musicat | Missing | S | `state/src/search.rs` `ask_outside`. |
| 4 | Hide the album, artist and shared-playlist hearts when the provider cannot save them | Broken | S–M | Needs a typed capability the views can ask (`music::features`). `screens/artist.rs:582`, `screens/detail.rs:616`, `client.rs:693-748`. |
| 5 | Search page: a suggestion click plays (cause to reproduce first) and leaves the page in a sensible state; a loading state instead of "No matches"; no empty Browse heading | Broken | M | `screens/search.rs:1308-1340,1416-1440,1562-1576,1891-1927`. |
| 6 | The failure toast stays while it offers an action, pauses on keyboard focus, and says the song was skipped | Incomplete | S | `state/src/toast.rs:8`, `state/src/playback.rs:4376-4394`, `chrome/toasts.rs`. |
| 7 | The names a listener sees outside the window say Musicat: window title, tray, SMTC and media overlay, taskbar | Wrong for Musicat | S | `remote/mod.rs:27-28`, `tray/`, `window_title.rs:14`. Strings inside pages are item 13. |

## P1: the everyday loop

Where every session starts and what keeps the music going.

| # | Item | Status | Size | Notes |
|---|---|---|---|---|
| 8 | Musicat Home: Continue listening, recently played (local history), recently added, albums, library mixes. Stop retrying an empty feed | Incomplete | L | Port Desktop's on-device Home (`src/widgets/musicat-home/`). "Recently added" needs a date-added column in the listing. Check that `tracks` has one; reading an existing column is not a schema change. |
| 9 | A basic radio and autoplay for Musicat tracks, built in the client from the library listing (same artist, album, era, likes), with no permanent recommendation architecture | Missing | M | Implement `music::features::Radio` in `crates/musicat`. Lights up "Start radio", the queue toggle and similar shelves with no backend work. Taken December 7 by the architecture/benchmark session, on its own branch from `musicat-search` (#9); open as draft #18. |
| 10 | Save the queue as a playlist | Missing | S | Queue header in `chrome/aside.rs:1202-1262`. Uses `create_playlist` and `add_track_to_playlist`. |
| 11 | A Musicat account section: who is signed in, invite a friend, sign out (revoking the session), change password. Musicat's own card and sign-in on Accounts | Incomplete | M | `screens/settings/accounts.rs`, `crates/musicat/src/lib.rs:55-61,136-139`. |
| 12 | Hide settings that never apply to a Musicat-only listener: Sessions, the Discord "Get Sonora" row, update rows, outside lyrics sources, offline and downloads, music folders, radio stations | Wrong for Musicat | M | Gate on the active provider rather than delete, so Sonora's own code stays mergeable. |
| 13 | Complete the Musicat rebrand across the native app and distribution | Wrong for Musicat | M | Audit all locales, About and help links, OS integration, Discord presence, installer and package display names, and release and support materials. Verify a packaged build presents Musicat as the product name on every surface. Audit inherited bundle IDs, protocol handlers and profile paths for migration impact before changing them. Preserve upstream credits and license notices. |
| 14 | A Musicat theme in charcoal and lavender, used by default | Missing | M | `assets/themes`, default at `state/src/settings.rs:1177`. |
| 15 | Search polish: version label and album on the best match | Incomplete | S | `screens/search.rs:1150-1158`. |
| 16 | Artist links go to the track's own artist; artists who only feature appear in Artists | Broken | M | `client.rs:472-476,731`. Grouping in the client listing; it does not touch recording identity. |
| 17 | Lyrics: say "Musicat is still looking" during rechecks, and offer a timing offset | Incomplete | M | `state/src/lyrics.rs`, `chrome/aside.rs`. |

## P2: parity with Desktop and polish

| # | Item | Status | Size | Notes |
|---|---|---|---|---|
| 18 | Outside playback for search results and mixed-source playlists | Missing | L | The planned follow-up to #9. |
| 19 | Song requests and the inbox, with a notification when a request is filled | Missing | L | Desktop: `musicatRequests.ts`, `musicatInbox.ts`. Uses existing tables. |
| 20 | Share links that open: an https link, or a registered `musicat:` handler | Wrong for Musicat | M | `client.rs:587-589`, packaging still registers `sonora:`. |
| 21 | Mini player | Missing | L | Desktop has one; Sonora has only workspace and fullscreen shells. |
| 22 | Playback speed, crossfade, sleep timer in the player bar | Missing | M | |
| 23 | Keyboard: like and mute shortcuts, a shortcut sheet, Shift+F10 menus, queue reorder and remove | Missing | M | `crates/input/src/shortcuts.rs`. |
| 24 | System-wide hotkeys | Missing | M | Desktop has global scope. |
| 25 | Track-change notifications, off by default | Missing | S–M | |
| 26 | Accessibility fixes: welcome artwork role, the arrow outside the button label, email focus on the welcome | Incomplete | S | `screens/welcome.rs:403-407`, `pages.ftl` `search-outside-open`. |
| 27 | Owner names on shared playlists, play counts and date added columns | Incomplete | M | `collection.rs:205-208`. |
| 28 | Artist pages with a cover mosaic from their albums | Incomplete | S | `client.rs:656` `artist_images`. |
| 29 | Lyrics source switcher and the owner's review source | Missing | M | `Lyrics::choose` is unused. |
| 30 | A desktop lyrics overlay | Missing | L | Desktop: `src/features/overlay/`. |
| 31 | Quiet the playlist relationship probe that warns on every launch | Incomplete | S | `collection.rs:170-194`. |
| 32 | Surface a restore failure instead of signing out silently | Broken | S | `crates/musicat/src/lib.rs:106-109`. |

## Proposed: not yet ranked

Added December 7, 2026 at the owner's request, from the investigation in
[`docs/research/musicat-audio-cache.md`](https://github.com/vincentt-cmd/musicat-native/blob/docs/architecture-synthesis/docs/research/musicat-audio-cache.md)
(PR #13). Neither is scheduled. **Current state, December 9, 2026:** neither is on `main`, where the
Musicat provider streams each play through `music::vault::Recording::through` without keeping it
(`crates/musicat/src/playback.rs`). Both are implemented together in musicat-native #64, an open,
unmerged pull request; they are not deployed or released.

| # | Item | Status | Size | Notes |
|---|---|---|---|---|
| 33 | Musicat audio cache: a played track is kept so the next play needs no download | Missing on `main`; built in #64 (open) | M | Owner decisions of December 9, 2026: the cache keeps the same bytes that streamed, in Sonora's vault on a shelf scoped to the Musicat account and project, so one account never reads another's. A complete cached track plays offline. There is no lease and no per-play blocking check: an online play uses the cached bytes at once, and a refused track or one the server no longer answers for is removed when the library next reconciles. Signing out removes that account's cache. The size limit stays configurable (`cache_gb`). |
| 34 | Downloads: songs, albums and playlists the listener chooses play with no network | Missing on `main`; built in #64 (open) | M–L | Same scoped shelf, in the downloads place, through the existing Download and Remove download actions. A single song is its own pin next to the albums and playlists that hold it; removing the last pin moves the song into the evictable cache rather than deleting it. No expiry. Signing out removes the account's downloads. |

Superseded proposal, kept as history (December 7, 2026): item 33 authorized every play through
`media` before using cached bytes and never played cached tracks offline; item 34 played offline for
30 days after the last successful authorization and was deleted when an online check was refused.
The owner replaced both on December 9, 2026 with the rows above.

## Parked: waits on an open investigation or a decision

| Item | Waits for |
|---|---|
| Listen Together in native: Sonora's session client with an adapted Sonora Sessions server under Musicat's control. Host-controlled playback by default, optional shared controls, members may add to the queue, host-only moderation, transfer and removal, with removal taking effect at once (membership revoked, connection closed, further commands refused); authenticated Musicat accounts only, with the room code as an invitation. Desktop keeps its Realtime rooms during the transition, with no cross-client rooms | A local prototype after the search benchmark (never publicly hosted), then the release requirements in PR #13's sessions review, section 13: authentication, roles, no private metadata leakage, revisioned state, concurrent queue edits, missed messages, membership revocation |
| Plays reported to Musicat, so history and "play again" follow the listener across devices | The synchronization investigation (it writes the shared activity tables) |
| Saving albums and artists | A backend decision: there are no album or artist like tables |
| Genres in Browse and genre pages | `tracks` has `genre` and `created_at` columns (checked December 7 on the local stack), so a genre list and "new" shelves need only a client read. Not scheduled yet. |
| Server-side search, artist and playlist search tabs | The search benchmark and decisions 0004 and 0005 |
| Lyrics fallback to LRCLIB for Musicat tracks with no suitable lyrics | Allowed by the owner, subject to recording verification, privacy requirements and the lyrics research |
| Downloads and offline play | Now proposed as item 34; the 30-day authorization decided December 7 was replaced on December 9, 2026 by downloads with no expiry |
| Remaining owner tools (songs table, health, backups, and viewing and retrying parked lyrics jobs) in native | After the listener path reaches parity |

## Not planned

- Bios, listener counts and follower counts: a private library has no source for them.
- Removing Sonora's other providers. They stay one click away under "Other ways to listen".
