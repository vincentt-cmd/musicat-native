# Outbound services audit

December 7, 2026, on `musicat-release-safety`. Every place the inherited Sonora code reaches a
Sonora-operated service, links to one, or names Sonora to the outside, and what the Musicat build
does with it. "Off" means nothing is sent unless the listener turns it on. The YouTube Music rows
were corrected on December 9, 2026 (UTC): the search switch they described was removed when
YouTube Music became a source that is always on (`2c7facfa`).

## Services that send data

| Service | Where | Before | Now |
|---|---|---|---|
| Update checks, downloads and installs from `api.github.com/repos/sonorahq/sonora` | `crates/state/src/updates/` | On by default on Windows, installs automatically | Disabled in the build: no check, no download, no staged install, no update settings |
| Installation counter at `sonora-stats.nolight.dev` | `crates/state/src/usage.rs` | Asked on Sonora's sign-in screen, ticked by default | Never asked, never sent |
| Sessions server at `sessions.sonorahq.org` | `crates/state/src/listening/` | Default server, also the fallback for an unreadable address | Never used. Settings have no Sessions server choice, a choice saved by an older build is not read, and Sessions are unavailable until Musicat has its own server (only a development build reads `SONORA_SESSION_SERVER`, and sends sessions to whatever server it names; a release build ignores it) |
| Discord cover upload to `covers.sonorahq.org` | `crates/artwork/src/lib.rs`, `crates/state/src/discord/` | On by default when presence is on | Upload off by default, and Sonora's server off by default |
| Cover lookup by title, artist and album on Deezer, iTunes and MusicBrainz | `crates/artwork/`, `crates/state/src/discord/` | On for every non-local track when presence is on | Only when the listener turns on "Find covers online", for any track whose own art cannot be shared |
| Contributors list from `api.github.com/repos/sonorahq/sonora` | `crates/state/src/contributors.rs` | When About opens | Kept: it is the upstream attribution, sends no library data, and only runs when About is opened |
| Contributor avatars from `github.com` | `crates/views/src/screens/settings/about.rs` | When About opens | Kept, as above |
| YouTube Music guest search | `crates/state/src/search.rs` | Every search | Always on, disclosed in [PRIVACY.md](../PRIVACY.md#search). YouTube Music cannot be dropped as a source, and a `false` an earlier build saved is read and ignored (`Settings::outside_search` in `crates/state/src/settings.rs`). Only the full search asks it, run with Enter or handed over from the quick search (`with_outside_sources` in `crates/views/src/root.rs`); the suggestions shown while typing do not |
| YouTube Music guest playback (stream and proof-of-origin token requests) | `crates/music/src/outside.rs`, `crates/state/src/playback.rs` | Not present | Only when the listener plays or queues a song from the On YouTube Music section, through the guest engine with no Google sign-in. The playback code still checks `Settings::outside_search`, but that setting is now always on, so no switch stops these loads |
| YouTube Music song saved in a Musicat playlist (video id, title, artists with YouTube's own id for each credited artist when the song carried one and named an artist rather than a plain video channel, album, length, YouTube cover address, explicit mark) | `crates/musicat/src/collection.rs` (`add_playlist_item`) | Not present | Sent to the Musicat project only when the listener adds a YouTube Music song to a Musicat playlist or saves a queue holding one; kept on that playlist's row, readable by whoever may open the playlist. The app sends at most 20 artists and drops empty names. The project checks each entry (only `name` and `id`; a name of at most 300 characters; an id that is null, empty or 1 to 64 letters, digits, `_` or `-`) and accepts the empty ids and names the Desktop app saves, while the table's existing 4,000-byte limit bounds the list. A reloaded credit opens the same artist; a credit without an id stays a page of its name. Covers from other hosts are left out. Nothing is sent to YouTube Music by saving |
| YouTube Music artist page (YouTube's own id for the artist, sent to YouTube Music as a guest without any account) | `crates/state/src/artist.rs` (`ask_outside`), `crates/youtube/src/client.rs` (`artist`) | Not present | When the page of a YouTube Music song's artist opens on Musicat and the credit kept YouTube's id for the artist, or a library artist's page opens whose profile is linked for sure (linked, not tentative) to a YouTube artist; asked again on refresh, after reconnecting, and in the background once the copy kept in `cache.sqlite` (`crates/state/src/artist_cache.rs`: text and addresses only, per account, 500 artists, 20 MiB, 30 days unused) is a day old, never in offline mode. Nothing from the account or library is sent. A credit without YouTube's id asks nothing. The description, picture and popular songs YouTube answers are shown without a source label (a description YouTube takes from Wikipedia keeps its own credit at its end), below any owner correction or confirmed profile, and the songs play through the guest engine |
| Owner's link of an artist to YouTube Music (the Musicat profile id and YouTube's own id for the artist, sent to the Musicat project) | `crates/state/src/artist.rs` (`link_outside`), `crates/musicat/src/artists.rs` (`link_outside`, `rpc/artist_set_identity`) | Not present | Only when the library owner pastes a YouTube Music artist link on an artist page and saves it; the project checks the owner again. A short link is fetched from its host first, like any opened short link. Nothing is sent to YouTube by saving |
| Musicat artist profile (artist name, sent to the Musicat project; the project's `artists` function then asks MusicBrainz with the name and, for the artist's songs that may be looked up outside, their titles and ISRCs; Wikidata, Wikipedia and Wikimedia Commons are reached only through links MusicBrainz and Wikidata confirm) | `crates/musicat/src/artists.rs`, backend `supabase/functions/artists` | Not present | When an artist page opens on Musicat, including the artist of a YouTube Music song, whose name and YouTube artist id go to the Musicat project only (never to YouTube) and become a provisional profile any signed-in account can open. A credit without YouTube's id sends nothing and opens on its name alone. For the profile itself the client talks only to the Musicat project. To show the profile's photo it downloads the Commons image address the project returns (`upload.wikimedia.org` or `thumb.wikimedia.org`, the only hosts the project accepts) straight from Wikimedia. That request shows Wikimedia the device's address and the photo, and nothing about the account or library. Outside lookups happen server-side, only for an artist credited on a shared song or a private song with `allow_external_lookup`, and the owner can set `app_settings.artist_enrichment` to `off`, or turn the background library pass on with `artist_library_pass(true)`. Song titles and ISRCs go to MusicBrainz only for songs that are shared or allow outside lookups, to tell same-named artists apart; a clear match links on its own (on by default, `app_settings.artist_autolink`), anything unclear waits for the owner, who can link, reject or undo through the project's owner functions (the app has no review screen yet). No album titles, other private songs or listener ids leave the project |

## Links and identity

| What | Where | Now |
|---|---|---|
| "Get Sonora" button on the Discord status | `crates/state/src/discord/mod.rs` | Removed from the status and the preview |
| "Listen on" button with a `musicat://` link | `crates/state/src/discord/mod.rs` | Sent only for https links |
| Discord status name | `crates/state/src/settings.rs` | Defaults to the service's name (Musicat) |
| Discord application id | `crates/state/src/discord/mod.rs` | **Still Sonora's.** Discord shows Sonora's application name and icon. Needs a Musicat Discord application, which the owner creates |
| Window title, app menu, tray, system media controls, exe product name | `crates/sonora/`, `crates/state/src/remote/` | Musicat, through `state::APP_NAME` |
| English strings where "Sonora" means this app | `assets/i18n/en-US/` | Musicat. Other locales still say Sonora until translated |
| About page: name, icon, contributors, license notice | `crates/views/src/screens/settings/about.rs` | Kept as Sonora's attribution. A Musicat About that keeps this credit is backlog item 13 |
| Community themes link to `sonorahq.org/themes` | `crates/views/src/screens/settings/appearance.rs` | Kept for now: it opens only when clicked. Revisit with the Musicat theme (item 14) |
| AI docs link to `sonorahq.org/docs/ai` | `crates/views/src/screens/settings/about.rs` | Kept with the attribution |
| Spotify playback keys FAQ at `sonorahq.org/faq` | `crates/state/src/playback.rs` | Kept: only shown on the Spotify path |
| Linux install notice linking to Sonora's README | `crates/views/src/chrome/notice.rs` | Kept for now; Linux builds are not shipped |

## Names shown inside other services

Only seen when the listener uses those providers under "Other ways to listen". Kept as Sonora, so
each stays consistent with its settings text; to revisit if those paths are offered to friends.

- Spotify Connect device name (`crates/spotify/src/connect/mod.rs`) and the Spotify access point
  system string (`crates/spotifyapis/src/access_point.rs`)
- Jellyfin client name (`crates/jellyfin/src/auth.rs`), Plex product (`crates/plex/src/tv.rs`),
  YouTube cast remote (`crates/youtube/src/cast.rs`), ListenBrainz client
  (`crates/scrobble/src/listenbrainz.rs`), teal.fm client (`crates/scrobble/src/tealfm.rs`)
- PulseAudio application name (`crates/sound/src/output/output_host.rs`), Linux only
- User-agents naming `github.com/sonorahq/sonora` for LRCLIB, Kugou, NetEase, lrc.red,
  MusicBrainz and the artwork lookups

## Packaging and release

Not shipped by this fork: CI builds a bare Windows exe, and the installer and release jobs are
gated off. Still Sonora's: the Inno Setup script and its file associations and `sonora:` protocol,
the macOS bundle id, the Flatpak and AUR manifests, the Linux desktop file, and the release and
nightly workflows. They must be replaced before any installer ships.

## Developer tools

The `sonora` CLI prints "Sonora" in its messages (`crates/cli/`). It is a developer tool and keeps
its name for now.
