# Privacy Policy

Musicat is a private music library: an owner uploads music and invites friends to listen. This app
is the native Musicat client, built on Sonora. It talks to the Musicat server it was built for, and
to other services only as this page lists.

Musicat does not send a listener's library, listening history or sign-in to any outside service
without the listener choosing it. On its own the app reaches the Musicat server, YouTube Music with
each full search the listener runs (YouTube Music is always a source and cannot be turned
off, see [Search](#search)), and the lyrics sources of non-Musicat tracks. The Musicat server makes
some outside lookups of its own, described under [The Musicat server](#the-musicat-server).
Everything else on this page happens only after the listener does something that needs it.

## The Musicat server

Signing in sends the email and password to the Musicat server, which answers with a session kept on
the device. While signed in, the app reads from that server the tracks the account may see, their
covers, likes, playlists and lyrics, and asks it for a signed link to each track it plays. Liking a
song or editing a playlist writes to it. Signing up with an invite sends the invite code, name,
email and password.

The Musicat server is run by the library's owner on Supabase. The app sends a private upload's
details only to that server, except through features the listener turns on that send what is
playing, such as Sessions, Discord rich presence and scrobbling, each described below. The server
itself names a song to an outside service only when the
song is shared, or when it is private and the owner allowed outside lookups for it (set for someone
else's upload only with that uploader's agreement). For such a song, the lyrics sources the owner
turned on may receive its title, artist, album, length and ISRC, each what its lookup needs, and
MusicBrainz may receive its artist's name, title and ISRC for the artist lookups below. When outside
lookups are not allowed for a private song, none of its details are sent. The audio and who is
listening are never sent, and a lookup never changes who can see a song.

Opening a Musicat artist asks the Musicat server for that artist's profile. The server, not the app,
may then look the artist up on MusicBrainz, Wikidata, Wikipedia and Wikimedia Commons to fill the
profile in. MusicBrainz receives the artist's name; Wikidata, Wikipedia and Commons are asked
only for the pages MusicBrainz and Wikidata link to the artist. To tell apart artists who share a
name, MusicBrainz also receives the titles and ISRCs of that artist's songs that are shared, or
private with outside lookups allowed. Album titles are compared on the server and never sent; other
private songs and who is listening are never sent either. A library artist is looked up only when
one of its songs is shared, or when the owner allowed outside lookups for its private songs. When those songs clearly
identify one MusicBrainz artist, the server links the profile to it on its own; a name alone, or
songs that fit several artists of the name, wait for the owner to decide, and the owner can undo
any link or turn automatic linking off. The owner can turn new lookups off, and can also turn on a
slow background pass that looks up the library's artists under the same rule.

If the owner switches artist lookups to YouTube Music, the server looks a library artist up there
instead of on MusicBrainz, under the same rule for which artists may be looked up. YouTube Music,
asked as a guest without any account, receives the artist's name as a search, and requests for the
artist pages of that name it finds and their song lists. The server compares song titles and
lengths itself: it does not send YouTube Music your song titles, ISRCs, album titles, files or who
is listening. It links a profile on its own only when one artist page of the name, and no other,
credits at least two of that artist's library songs with the same title and a length within three
seconds, and the owner has not turned automatic linking off. Artist pages that fit less clearly
are offered to the owner to review, and an artist with no YouTube Music artist page of its name is
left without one. The owner can link or reject a page by hand, and an owner's choice is never
overridden. What is already stored from MusicBrainz, Wikidata, Wikipedia and Commons stays stored,
but once an artist is linked to a YouTube Music page, the artist's page shows that page's biography
and portrait instead, unless the owner set their own.

Opening the artist of a YouTube Music song sends the Musicat server the artist's name and YouTube's
own id for the artist, as the song credited them. The server keeps a profile of that artist, which
any signed-in account can open, and looks it up the same way, except that MusicBrainz also
receives YouTube's channel id for the artist, to find the MusicBrainz artist linked to that channel.
Such a profile never shows which library songs credit the artist. The same page also asks YouTube
Music, as a guest without any account, for that artist's own page by YouTube's id for the artist,
and shows the description, picture and popular songs YouTube gives. A
library artist's page asks YouTube Music the same way only when its profile is linked for sure to
a YouTube artist. The profile and what YouTube Music answers are kept as text in the app's
cache file on this device, filed under the signed-in account, so going back to the artist, even
after a restart, shows it at once: the description, the picture's address, the popular songs'
titles, ids and cover addresses, the credits, YouTube's id for the artist and when it was read.
No audio, picture or address that expires is kept, so a kept picture still needs the network to
show. At most 500 artists and 20 MiB are kept, an artist nobody opens for 30 days is dropped, and
one read more than a day ago is asked for again in the background while it shows, never in
offline mode. Signing out drops that account's kept artists, and Clear cache drops them all. When the library
owner links an artist to a YouTube Music page by pasting its link, the app sends the Musicat server
the artist's profile id and YouTube's id for the artist, and a short link is first fetched from its
host to see where it points. An
artist credited without YouTube's id gets no profile, asks YouTube nothing and opens on its name
alone, so artists who only share a name are never shown as one.

A profile's photo comes from Wikimedia Commons, and the app downloads it straight from Commons'
image server (`upload.wikimedia.org`) to show it. Like any web request, that one shows the server
the device's network address and which photo was asked for. It carries nothing from the account
or the library.

## The Musicat account

A run that is configured with the Musicat application's client id and API address, at runtime or
when the build was made, signs in to the Musicat account in the browser. Without them the email and
password sign-in of [The Musicat server](#the-musicat-server) is used. The two are separate, and a
sign-in made one way is not used by the other.

Continue in browser on the sign-in screen opens the system browser at Musicat's sign-in service,
account.vinn.network, where the listener signs in. The app never sees the password. The browser
comes back to a temporary listener on this computer alone (127.0.0.1), which closes as soon as the
sign-in ends. The app asks the sign-in service for the account's name, username and email, and for
a refresh token so the sign-in lasts beyond the run. It then gives the access token to the Musicat
API, which answers with the Musicat account it belongs to.

The access token and the account's name, username, email and Musicat account id are held in memory
for the run. The refresh token is kept in the operating system's keychain, in an entry of this
Musicat install alone, with the sign-in service, the client and the Musicat API it was issued for,
the Musicat account id and the account's subject at the sign-in service. When Musicat starts, and
whenever an access token is about to run out, it trades the refresh token with the sign-in service
for a new one, and keeps the refresh token the service hands back. If the sign-in service or the
Musicat API turns the sign-in away, the kept sign-in is removed and the listener signs in again.
If either cannot be reached, it stays for a later try.

The Musicat account's library is its playlists, and the Musicat API keeps nothing else for it. A
playlist's name and an id the app makes up are sent when it is made. Adding, removing or
reordering songs rewrites the playlist, and the app sends its whole list of songs, including any
from other services already in it. For each song it sends the service, its id there, the title,
artists, album, length and cover address. Songs of other services cannot be added or played from a
Musicat playlist. The playlists come back from the Musicat API when the listener opens them.
Playing a YouTube Music song from one asks YouTube Music for its stream as a guest, as under
[Search](#search).

Signing out removes the kept sign-in from this computer's keychain and ends the account for the
rest of the run. It sends nothing to the sign-in service or the Musicat API, so it does not revoke
tokens or end the sign-in service's own session in the browser, which the browser keeps as it does
for any website. The app's local log notes that a browser sign-in started, succeeded, was kept, was
cancelled or failed and why, without naming who signed in.

## Search

A search looks in the Musicat library, which the app keeps on the device, so the query itself goes
nowhere for that part.

YouTube Music is always on as a source and cannot be turned off; an earlier build's saved choice to
leave it out is ignored. A full search, run with Enter on the search screen or handed over from the
quick search, is also sent to YouTube Music as a guest, without any account, and its results are shown under Musicat's. Nothing from the
library is sent with it. The suggestions shown while typing, on the search screen or in the quick
search, do not ask YouTube Music. Playing or queueing one of those results asks YouTube Music, again as a
guest, for that one song's stream, just before it plays or is fetched ahead. Such a song is not
saved to favorites, reported as played or used to start a radio. Only when the listener puts one in
a Musicat playlist does Musicat receive it: its YouTube video id with the title, artists, album,
length, cover address and explicit mark the listener saw, and YouTube's own id for each credited
artist when the song carried one and named an artist rather than a plain video channel, as a fan
upload does. At most 20 credited artists are saved and any after them are left out. All of it is
kept on that playlist's row and shown to whoever may open the playlist. Saving asks YouTube nothing.

## Updates and the installation count

This build does not look for updates and does not report its installation. Sonora's updater and
installation counter are switched off in Musicat, because both are Sonora's services.

## Lyrics

Lyrics of Musicat tracks come only from the Musicat server, which receives the track's id. No other
lyrics source is asked about a Musicat track.

For tracks from other services and local files, lyrics are on by default. While they are on, Musicat looks up lyrics for every track that plays and for the next one in the queue, whether or not the lyrics are on screen. Each enabled source receives the track's title and artist, and some also receive its album and length. Tracks from local files are looked up too.

The sources on by default are:

- lrc.red, listed as "Apple Music" in the settings, which receives title, artist, album and length
- LRCLIB, which receives title and artist
- YouTube Music, searched as a guest with title and artist, even without a YouTube account
- Spotify, searched with title and artist through the signed-in account, only when a Spotify account is signed in

Kugou and NetEase are off by default. When turned on, they receive the title and artist. Subsonic, Jellyfin and Plex servers are asked only for lyrics of their own tracks.

Lyrics can be turned off entirely, per source, or for local files alone in the settings. Offline mode stops all online lookups.

## Streaming and third-party services

When you use Spotify, Apple Music, YouTube Music, Deezer, Tidal, Subsonic, Jellyfin, Plex or another online integration, Musicat communicates with that service as needed to provide what you asked for. Data handled by those services is subject to their own privacy policies and terms.

Some services are told what you play. Apple Music receives a report for every catalog track played. Subsonic, Jellyfin and Plex servers receive now-playing and stop reports with the playback position. To check that the network is up, Musicat opens a connection to the current service's host.

Plex and Jellyfin receive the computer's hostname as the device name with their requests, along with a random identifier Musicat keeps on the device. Plex sees the same identifier for every Plex account on the device, and Jellyfin gets a new one at each sign-in.

Signing in to YouTube Music, Apple Music, Deezer or Plex opens the service's own sign-in page in a separate window that keeps no cookies or data after it closes. To play YouTube tracks, Musicat may load a YouTube page in a hidden window of the same kind, where Google's own scripts check that playback comes from a real client.

## Protected playback

Apple Music tracks are encrypted, and playing them needs Google's Widevine module. When no browser on the device already has a copy, Musicat asks before downloading it from Google (update.googleapis.com), then shows Google's terms from the download and installs the module only once the user accepts them. Google receives the operating system and processor architecture. After Musicat installs the module, it asks Google for a newer version each time it starts.

Spotify plays through Spotify's own player program. Musicat asks before downloading it from Spotify (soloist-builds.spotifycdn.com) and afterwards downloads new versions without asking.

## Spotify Connect

When a Spotify account is signed in, Musicat shows up as a Spotify Connect device by default, so Spotify's apps can see what it plays and control it. To do this, Musicat sends Spotify a device name and a device identifier.

With the default naming, the device name contains the computer's hostname, as in "Sonora (my-laptop)". Every device signed in to the same Spotify account shows this name in its device list. The name can be changed to "Sonora" alone or to a custom name, and Spotify Connect can be turned off, in the settings.

The device identifier is created once and kept on the device, so Spotify sees the same identifier every time Musicat starts. Starting, joining or managing a Jam sends this identifier to Spotify too.

When Spotify's player is paired with an account, it announces itself on the local network.

## Google Cast

While YouTube Music is the current service, Musicat looks for Google Cast devices on the local network and asks each one it finds whether it can play YouTube. Casting to a device gives that device and YouTube a random identifier that Musicat keeps on the device. This is controlled by the same setting as Spotify Connect and is on by default.

## Sessions

Sessions let people listen together through a Sessions server. Musicat has no Sessions server of
its own yet and the settings offer no choice of one, so Sessions are unavailable in released
builds, which also ignore the `SONORA_SESSION_SERVER` environment variable. Only a development
build reads that variable and sends sessions to the server it names. A server chosen in the settings of an older build, Sonora's official one at
sessions.sonorahq.org or the listener's own, is no longer used. Nothing is sent until the listener
starts or joins a session.

While in a session, the app sends the server and every other member:

- the display name of the signed-in account, and its profile picture link when the service's pictures are public
- which services the user is signed in to
- the playing track and up to 100 upcoming tracks, with their title, artists, album, length and ISRC, and their cover link when the service's covers are public
- whether playback is paused and where it is in the track

Local files are never shared with a session. Covers from Musicat, Subsonic, Jellyfin and Plex are
never sent, since their links lead to the listener's own server.

## Shared links

Opening a spotify.link or Deezer short link (link.deezer.com, deezer.page.link or dzr.page.link), or a YouTube channel link written with an @ handle, makes Musicat fetch that link from its host to find out where it points. The host receives the request like it would from a web browser.

## SponsorBlock

SponsorBlock is off by default. When it is on, Musicat asks SponsorBlock (sponsor.ajay.app) which parts of a YouTube video to skip. The request carries only the first four characters of a hash of the video's ID, and SponsorBlock answers with every video it knows whose hash starts the same way. SponsorBlock can only narrow the video down to those, and it can tell which one it was when no other video shares the prefix.

## Discord rich presence

Discord rich presence is off by default. When it is turned on and Discord is running on the same
computer, the app sends Discord the title, artist and album of the playing track, a cover when one
can be shared, and when it started. Discord shows this on the user's profile. The status can carry
a button to the track on its service, which is left out when the service has no web link for it, as
for Musicat. The settings can hide the track details, so the status only says that music is
playing. The status currently connects through Sonora's Discord application, so Discord shows that
application's name and icon.

Discord can only show a cover it can download. When the track's own cover cannot be shared, as for
Musicat, local files and Subsonic, Jellyfin or Plex tracks, nothing more is sent by default. Two
choices in the Discord settings change that:

- "Find covers online" searches public catalogs for a cover by the track's artist and album, or its title when it has no album: Deezer first, then iTunes, then MusicBrainz and the Cover Art Archive. Those services receive the title, artist and album.
- "Upload covers" uploads a copy of the cover, at most 512 pixels wide, to a cover server the listener sets. Sonora's cover server at covers.sonorahq.org is used only if the listener turns it on. The server keeps the picture for three hours and serves it to anyone with its link; the app uploads it again every two and a half hours while the status stays up.

## Scrobbling

Scrobbling is off until an account is linked in the settings. Musicat can scrobble to Last.fm, Libre.fm, ListenBrainz, a self-hosted Maloja server and teal.fm. A linked service receives the artist, title, album and length of each track played long enough to count, and when it was played. Last.fm, Libre.fm, ListenBrainz and teal.fm are also told which track is playing right now.

teal.fm has no server of its own to send listens to. Musicat signs in to the user's ATProto account, usually on Bluesky, with an app password and writes each listen and the current track as records in that account's repository. Those records are public, like posts, and teal.fm and any other ATProto app can read them. To find the account's server, Musicat looks the handle up on the handle's own domain, then on Bluesky's public API, and reads the account's identity document from the PLC directory or the domain of a `did:web` identity. To link each listen to a recording, Musicat also looks the track up on MusicBrainz by its ISRC, or by its title and artist.

The keys, tokens and app passwords that link these accounts are stored in Musicat's accounts folder next to the streaming sign-ins, in files on Linux and macOS only the user can read.

## About page

The About section of the settings loads contributors' profile pictures from GitHub when it is opened.

## Authentication credentials

Authentication credentials used by Musicat are stored locally on the user's device.

Musicat does not transmit Spotify, Apple Music, YouTube Music, Deezer, Tidal, or other provider credentials to Musicat-operated servers.

Credentials are sent only to the relevant third-party service when required for authentication or API requests.

## Local data

Musicat stores application data locally on the user's device, including settings, playback state, provider credentials, local-library information, and other application state required for the application to function correctly.

By default, Musicat keeps the tracks you play on disk, so playing them again downloads nothing. This cache takes up to 2 GB, which can be changed in the settings, and Spotify keeps up to 1 GB more of its own files. Tracks you download are kept until you remove them. Played and downloaded tracks are encrypted with a key held in the operating system's keychain, or in a key file only the user can read when no keychain is available. Downloads from Subsonic, Jellyfin and Plex servers are the exception and are kept as ordinary audio files. Spotify's files stay encrypted under Spotify's own key. Turning off "Keep played tracks" deletes the played tracks and leaves downloads alone.

Musicat songs are kept under the account that played them and play offline from this computer without asking Musicat's servers first. While online, Musicat checks behind a kept song as it plays: a cached copy is deleted when the song was removed or its file replaced, and a download is fetched again when its file was replaced. Each time it syncs online, at sign-in, on reconnecting and hourly, Musicat also asks for every downloaded song and deletes the downloads of songs that were removed. A copy stays on this computer until then, however long it was offline. Nothing is asked while Musicat plays offline, offline mode included. Signing out of Musicat deletes the songs that account kept in the cache and no other account's. Downloaded Musicat songs stay, encrypted, until you remove them, and are listed and opened only for the account that downloaded them. Removing a download moves the song, still encrypted, into the cache, where it is deleted when the cache needs room or the account signs out.

Musicat also keeps your Home page and the playlists you open whole, as text, so a revisit or a restart shows them at once while they are asked for again. Home, its Quick picks included, and the playlists you opened show from this copy while your account signs back in or is offline, and the copy is checked against the account once it has signed in. They are filed under the signed-in account and the service, and another account never reads them. Home is kept for 14 days, and up to 100 playlists for 30 days after you last opened them, together at most 32 MB of each. Editing, deleting or leaving a playlist drops its copy. Signing out drops that account's copies, and Clear in Settings → Playback drops them all. No pictures or audio are kept this way.

## Logs

Musicat may write diagnostic logs locally on the user's device.

These logs are not uploaded to Musicat-operated servers.

Users may choose to share logs manually when reporting bugs or requesting support.

## Changes to this policy

Material changes to this policy are published in the Musicat Native repository.

## Contact

Privacy questions about a Musicat library go to its owner. Questions about this app can be raised
in the Musicat Native repository: https://github.com/vincentt-cmd/musicat-native
