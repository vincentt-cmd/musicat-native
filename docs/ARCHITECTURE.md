# Musicat architecture

What exists in this repository and its sibling `musicat-api` after the Authentik-only cutover.
Goals and status are in [ROADMAP.md](ROADMAP.md). When this file and the code disagree, the code is
right and this file needs a fix. This file says nothing about what is deployed to production.

## What Musicat is

A desktop music player with a Musicat account. The account signs in through the browser and keeps
playlists of songs from other services, which play through the client's own providers.

## Repositories

| Repository | Role |
|---|---|
| `vineyard-hq/musicat-desktop` (this one) | The native desktop client, a fork of [Sonora](https://github.com/sonorahq/sonora) (Rust, GPUI, GPL-3.0-or-later) |
| `vineyard-hq/musicat-api` | The Musicat API (Node.js, Fastify, PostgreSQL 17), which keeps accounts and playlists |
| `music-app` (private) | The legacy Supabase backend and its deployment record. This client no longer uses it |

## Runtime

```
 desktop client ── browser sign-in (OIDC, PKCE) ── Authentik at account.vinn.network
        │
        └── access token ── Musicat API at musicat-api.vinn.network ── PostgreSQL 17
```

- **Identity.** The Musicat application in Authentik, issuer
  `https://account.vinn.network/application/o/musicat/`. The client signs in through the system
  browser with a loopback redirect, and keeps the refresh token in the system keychain entry of
  its instance. The issuer, client id and API address are constants in
  `crates/identity/src/config.rs`. `MUSICAT_CLIENT_ID` and `MUSICAT_API_URL` override the last two
  at run time only, and no build-time environment changes them.
- **Musicat API.** Every route but `/health` and `/ready` takes the Authentik access token as a
  bearer token, checks it locally and against Authentik's UserInfo, and makes an account for a new
  issuer and subject. `GET /me` answers with that account. `GET /playlists`, `POST /playlists`,
  `GET /playlists/:id` and `PUT /playlists/:id/tracks` list, make, read and rewrite playlists. A
  rewrite sends the whole ordered list against the revision it was read at, and a stale revision is
  refused. A playlist song is a `youtube_music` or `soundcloud` source with that service's id and
  the title, artists, album, length and cover the listener saw.
- **Playback.** YouTube Music songs play through the YouTube Music guest engine. SoundCloud songs
  are listed but do not play. The account has no catalogue, uploads, search, lyrics, likes or radio
  of its own.
- **Sign-out.** Local only. The client forgets the kept sign-in and revokes nothing at Authentik or
  the API. Manage account opens `https://account.vinn.network/if/user/#/settings`.

## The native client

The crate layout and dependency rules are in [AGENTS.md](../AGENTS.md). The Musicat parts are below.

| Place | What it does |
|---|---|
| `crates/identity` | The browser sign-in, the kept refresh token and `GET /me` |
| `crates/musicat` | `BrowserProvider`, the playlists the Musicat API keeps, and `MusicatLyrics`, which keeps tracks of the legacy library from every outside lyrics source |
| `crates/music` | `MusicProvider`, `MusicApi` and the optional features every provider implements |
| `crates/instance` | Which Musicat this process is, which names its folders, pipe and keychain entry, with debug builds as a separate `dev` instance |
| `crates/sonora/src/main.rs` | Where providers are registered |

## Historical

Before the cutover, Musicat was a shared library on Supabase (music-app). Listeners signed in with
an email and password or an invite code, the owner uploaded recordings to Cloudflare R2, and the
client played, downloaded and looked up lyrics and artist profiles for them through Supabase Edge
Functions. This client no longer signs in to that backend or offers those features. Whether that
backend still runs is recorded in music-app, not here.

## Rules that hold across all of it

- Tracks of the legacy library are never sent to an outside lyrics source.
- No metadata goes to a third party beyond what [PRIVACY.md](PRIVACY.md) describes.
- Nothing experimental is merged into `main` or deployed to production without the owner's word.
