# Assessment: Musicat Native as a listener meets it

> **Dated December 7, 2026**, on `musicat-search` at `66489e3`, before musicat-native #25 and the
> later merges. Code locations and findings may no longer hold on `main`; check the code first.

December 7, 2026, on `musicat-search` at `66489e3`. See the [README](README.md) for method and
limits.

## The short version

Sonora's interface is mature: back and forward navigation, a customizable sidebar, title bar and
player bar, a full queue, an equalizer, word-timed lyrics, rebindable shortcuts, a tray, OS media
controls and accessibility roles throughout. Almost none of that needs rebuilding.

The gap is that the Musicat provider feeds only part of it. It implements playback, the track,
album and artist listings, track likes, playlists (create, rename, delete, add, remove, reorder),
search, lyrics and invites. It registers one optional feature, `PlaylistOrder`
(`crates/musicat/src/lib.rs:150`); Subsonic registers 13. Where a screen asks for something
Musicat does not provide, Sonora's screen falls back to empty, and in three places to a button that
always fails.

The other gap is that the build still behaves as Sonora toward the outside world: it checks
Sonora's GitHub releases with automatic installs on, its names and strings say Sonora, and several
optional services default to Sonora's servers.

Legend: **Sonora** works as inherited. **Musicat** was added by Musicat. **Incomplete**,
**Broken** and **Missing** are as named. **Wrong for Musicat** works, but does the wrong thing in a
Musicat build.

## Home

| | |
|---|---|
| Sonora | Shelves from the provider's home feed, a Quick picks deck, skeletons, offline and retry states (`crates/views/src/screens/home/mod.rs`, `crates/state/src/home.rs`). |
| Musicat | Nothing of its own. |
| Incomplete | Musicat has no home feed, so the page is a Quick picks grid drawn at random from the library (`state/src/home.rs:391-403`). A new account with no likes sees "Like a few songs and they will show up here" and nothing else. |
| Broken | The empty feed is treated as a failure and retried at 3, 10 and 30 seconds, redrawing shelf skeletons each time (`state/src/home.rs:326-339`). |
| Missing | Continue listening, recently added, albums, recently played, mixes. Musicat Desktop has all of these, built on the device (`src/widgets/musicat-home/`), and the native listing already carries what they need (title, artists, album, year). |
| Compared | Spotify, Apple Music and Desktop open on "jump back in" and recent items. Feishin and Supersonic open on recently added and most played. A random grid is the weakest first screen of any of them. |

## Navigation

| | |
|---|---|
| Sonora | Back and forward, 18 destinations, pins with drag reorder and drop-to-playlist, a Customize page for the title bar, sidebar and player bar, nav items that hide when the provider lacks them (`crates/router/`, `crates/views/src/chrome/sidebar_left.rs`, `screens/customize.rs`). |
| Missing | A recents list in the sidebar (Spotify, Apple Music). |
| Wrong for Musicat | Library tools that never apply to a Musicat-only listener stay in reach: Music folders, Radio stations, the Provider startup choice. |

## Artist, album and song pages

| | |
|---|---|
| Sonora | Play, shuffle, heart, popular tracks, releases with filters, appears on, about, more by, similar, credits (`screens/artist.rs`, `screens/detail.rs`, `screens/song.rs`). |
| Musicat | Album pages work from synthetic `al:` ids. |
| Broken | The artist heart (`screens/artist.rs:582`) and album heart (`screens/detail.rs:616`) are drawn for every provider. Musicat's `set_artist_saved` and `set_album_saved` always fail with "the musicat prototype does not change likes" (`crates/musicat/src/client.rs:719-721,746-748`). The heart on someone else's shared playlist fails the same way (`client.rs:693-700`). |
| Incomplete | Artist pages have no image, banner or bio (`client.rs:623-658`); "popular" is every track by the artist in id order. Credits are empty (`client.rs:592`). No similar or related shelves, because there is no radio. |
| Broken (by reading, not yet seen in the app) | A track's artist link carries the album artist's id (`client.rs:472-476`), so a featured artist on a compilation opens "Various Artists". Artists who are never an album artist are missing from the Artists list (`client.rs:731`). |
| Compared | Spotify and Apple Music lead artist pages with an image and top tracks by plays. Desktop shows its library albums per artist. For a private library, a cover mosaic plus albums and tracks is the realistic target, not bios. |

## Playlists and library management

| | |
|---|---|
| Sonora | Sorting, filters, multi-select with select-all, drag in tables, smart playlists, the playlist editor (`screens/library/`, `shared/tracks/`, `shared/smart_playlist.rs`). |
| Musicat | Create, rename, delete, add, remove and reorder (`crates/musicat/src/collection.rs:322-506`, `PlaylistOrder`). Desktop cannot rename or drag-reorder, so native is already ahead here. |
| Incomplete | Other people's playlists show an empty owner name (`collection.rs:205-208`). No cover or visibility controls. Playlists holding YouTube Music or SoundCloud songs refuse reordering, and their outside songs cannot play until outside playback lands (the follow-up to #9). |
| Missing | Save the queue as a playlist (Spotify, Apple Music, Feishin, Strawberry all have it, and Musicat already supports the two calls it needs). Play counts and date added columns. |
| Log noise | Every launch sends `GET /rest/v1/playlists` with a count of `playlist_external_tracks` first, gets 400 where that relationship is absent, then retries without it (`collection.rs:170-194`). Expected, but it warns in the log every time. |

## Search

| | |
|---|---|
| Musicat | Library first, YouTube Music in its own section, version labels, exact-recording playback, find another version (#9). |
| Broken (seen December 7) | Clicking a song in the search page's suggestion dropdown did not start playback, and the page then showed an empty "Browse" heading while the field still held the query. The page shows results only after a full search runs (`screens/search.rs:1562-1576,1891-1927`). Retested December 7: suggestion rows played by click (4 times, including from a fresh launch) and by Enter. In the earlier reports, two songs had no audio file on the local stack, so storage returned 404 and the failure toast appeared. Two synthetic first clicks never reached the app. The empty Browse page is fixed in #12. |
| Broken | The full results list shows "No matches" while the Musicat listing is still loading; it never checks `is_loading()` (`screens/search.rs:1416-1440`). |
| Broken | Browse draws a heading over nothing, because Musicat has no genres (`screens/search.rs:1308-1340`). |
| Incomplete | The best-match card shows no version label or album, unlike the rows below it (`screens/search.rs:1150-1158`). Artist and playlist tabs are always empty for Musicat. |

## Playback queue

| | |
|---|---|
| Sonora | History, now playing and up next; drag reorder and drop to remove; remove with undo; clear and reset; play next, add to queue, play last; shuffle and repeat; saved across restarts (`chrome/aside.rs`, `state/src/queue.rs`). |
| Missing | Radio and autoplay. The toggle and "Start radio" need the `Radio` feature (`chrome/aside.rs:1210-1217`, `shared/menus/context.rs:395-403`), so a Musicat queue simply ends. Spotify, Apple Music, Desktop and Feishin all keep playing. `music::features::Radio` can be implemented in the client from the listing Musicat already holds. |
| Missing | Save queue as playlist; keyboard reorder and remove in the queue panel. |

## Playback controls and errors

| | |
|---|---|
| Sonora | Seek, volume with mute memory, fullscreen, output picker, equalizer, gapless, a sleep timer in Settings, taskbar progress (`shared/transport.rs`, `chrome/player_bar.rs`, `chrome/output_picker.rs`). |
| Musicat | Ranged seeking, signed-link renewal after six hours (`crates/musicat/src/playback.rs`). Find another version on the failure toast. |
| Incomplete | The failure toast lingers 4 seconds (`state/src/toast.rs:8`). Its action does not extend that; Sonora's Widevine toast uses `.lasting()` and this one does not (`state/src/playback.rs:4376-4388`). Meanwhile the queue has already skipped to the next song (`playback.rs:4390-4394`), so the toast reads as if playback stopped when it did not. |
| Missing | Crossfade, playback speed, a mini player, the sleep timer in the player bar. Desktop has speed and pitch and a mini player. |

## Lyrics

| | |
|---|---|
| Sonora | Word and syllable karaoke, romanization, instrumental, missing, failed and offline states (`chrome/aside.rs:2041-2056`). |
| Musicat | Musicat is the sole source for Musicat tracks (`crates/logic/src/lyrics.rs:68-82`); v2 answers with TTML, enhanced LRC and plain text; pending answers rechecked while the panel is visible. |
| Incomplete | While Musicat is still looking, the panel only says loading, for up to several minutes of rechecks. `Lyrics::choose` exists (`state/src/lyrics.rs:320`) but nothing offers a choice. |
| Missing | A timing offset, a source switcher, translation display beyond TTML's own text. The owner's review source that Desktop has. Desktop's desktop lyrics overlay. |
| Decision needed | Whether a Musicat track with no Musicat lyrics should fall back to LRCLIB on the device. Today it never does, by design (`sole()`). This is a lyrics product decision, not a quick fix. |

## Context menus

| | |
|---|---|
| Sonora | Consistent menus on tracks, albums, artists, playlists and queue rows: play next, queue, radio, go to album or artist, details, add to playlist, library, copy link (`shared/menus/context.rs`). Arrow keys, Tab and Enter work inside an open menu. |
| Broken | "Add to library" on artists and albums fails for Musicat (above). |
| Wrong for Musicat | "Copy link" copies `musicat://track/<id>`, which only this app reads back. No OS handler is registered, so a pasted link is dead anywhere else. |
| Missing | Opening a menu from the keyboard (Shift+F10 or the Menu key). |

## Settings

| | |
|---|---|
| Sonora | Sixteen pages (`crates/router/src/lib.rs:173`). Pages tied to features Musicat lacks already hide: SponsorBlock, AI filter, Widevine, Soloist, Spotify Connect. |
| Incomplete | Musicat is one card among ten providers on Accounts, with a generic icon (`views/src/shared/mod.rs:67-77`). Signing in from there uses Sonora's server, username and password dialog with no hint (`crates/musicat/src/lib.rs:55-61`). Sign-out is an icon button and does not revoke the session on the server (`musicat/src/lib.rs:136-139`). |
| Wrong for Musicat | Still shown to a Musicat-only listener: Sonora Sessions with "Use the official Sonora Sessions server", the Discord page with "Get Sonora", update channel and automatic updates, lyrics sources that never apply to Musicat tracks, offline mode and downloads. |
| Missing | A Musicat account section: who is signed in, invite a friend, sign out, change password. A switch for searching outside sources. |

## Keyboard shortcuts

| | |
|---|---|
| Sonora | 23 rebindable shortcuts in Settings → Keybinds (`crates/input/src/shortcuts.rs:133-331`); OS media keys through SMTC and MPRIS (`state/src/remote/souvlaki.rs`). |
| Missing | Shortcuts for like, mute and speed; a shortcut sheet; system-wide hotkeys (Desktop has global, in-app and mini-player scopes); keyboard reorder and remove in the queue. |

## Native desktop integration

| | |
|---|---|
| Sonora | Tray, SMTC and MPRIS, taskbar thumbnail buttons and progress, saved window bounds. |
| Musicat | Its own profile folder, single-instance pipe and launch-at-login entry (`state/src/autostart.rs`). |
| Wrong for Musicat | **The updater checks `api.github.com/repos/sonorahq/sonora/releases`** (`state/src/updates/mod.rs:24`), on by default on Windows, with automatic installs on (`state/src/settings.rs:933-934`). A portable build only shows a "Sonora is out" card today, but an installed Musicat build would install Sonora silently. Window title, tray, SMTC and taskbar all say Sonora. The packaging still registers `sonora:` and Sonora's file associations. |
| Missing | A `musicat:` protocol handler; track-change notifications (Desktop has them). |

## Loading and error states

| | |
|---|---|
| Sonora | Retry states on Home, Search, Genre, Artist, Detail and Song; a full-screen offline state; skeletons on Home. |
| Musicat | The welcome screen's busy, error and invite states (`screens/welcome.rs`). |
| Broken | Search "No matches" while loading; empty Browse; Home retrying an empty feed (above). |
| Silent | A restore error that is neither offline nor an auth failure signs the listener out without a word (`crates/musicat/src/lib.rs:106-109`). |

## Accessibility

| | |
|---|---|
| Sonora | AccessKit roles on buttons, forms and inputs; reduced motion (`crates/ui/src/motion.rs`); theme text sizes. |
| Musicat | The welcome screen and outside search follow the conventions: headings, alert and status roles, labelled fields, list box positions. |
| Incomplete | The welcome artwork has no image role or label (`screens/welcome.rs:403-407`). The arrow in "Open in YouTube Music ↗" is part of the label a screen reader reads. Toasts pause on hover but not on keyboard focus, so a keyboard user has 4 seconds to reach "Find another version". |

## Visual consistency and branding

| | |
|---|---|
| Sonora | One component set and theme tokens; Musicat's screens use them. |
| Missing | A Musicat theme. The intended charcoal and lavender is not a theme; the default is Sonora's "dark" (`state/src/settings.rs:1177`). |
| Wrong for Musicat | "Sonora" appears 81 times in the en-US strings, including "Welcome to Sonora", "Open link in Sonora" and "Hide/Show Sonora". About, FAQ and themes links go to sonorahq.org. |

## Privacy

| | |
|---|---|
| Musicat | Lyrics for Musicat tracks are asked of Musicat only. |
| Undisclosed | Every search is also sent to YouTube Music as a guest, with no switch, and `docs/PRIVACY.md` is still Sonora's text. |
| Wrong for Musicat | Defaults that point at Sonora's servers: Sessions (`state/src/listening/server.rs:10`), Discord cover upload (`crates/artwork/src/lib.rs:28`), the install counter behind Sonora's sign-in screen (`state/src/usage.rs:10`). Discord presence starts off, but once on, its "Listen on Musicat" button carries a `musicat://` link and "Get Sonora" is on by default (`state/src/discord/mod.rs:826-844`). |

## What a Desktop listener would lose by switching today

From Musicat Desktop's inventory, ordered by how much listeners rely on them:

1. Home with Continue, Play again, mixes and recents. Native: random grid.
2. Radio and autoplay. Native: the queue ends.
3. Listen Together on Musicat's own Realtime. Native: Sonora Sessions through Sonora's server.
4. Song requests and the inbox with notifications. Native: missing.
5. Mixed-source playlists that play. Native: outside songs do not play yet.
6. Plays recorded in Musicat, so history follows the listener. Native: history stays on the device.
7. The lyrics overlay, the mini player, speed and pitch. Native: missing.

Native is already ahead on playlist rename and reorder, the queue, the equalizer and output
picker, gapless playback and OS integration. Startup, memory and CPU have not been compared yet;
that comparison is owed in the architecture review.

Owner tools (uploads, the songs table, library health, invites, backups) stay in Desktop for now.
They are not on the listener path, and moving them is a later decision.
