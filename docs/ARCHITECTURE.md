# Musicat architecture

What exists, as of musicat-native `main` at `566a5955` and music-app `main` after #14. Proposals
are marked as such and live in [decisions/](decisions/README.md). Goals and status are in
[ROADMAP.md](ROADMAP.md). When this file and the code disagree, the code is right and this file
needs a fix; for production state, music-app's [`docs/DEPLOYMENT.md`][deploy] is the record.

## What Musicat is

A shared music library. The owner uploads recordings, friends sign in with an invite and play
them, and each upload keeps its own identity, lyrics and place in playlists.

## Repositories

| Repository | Role |
|---|---|
| `vincentt-cmd/musicat-native` (this one) | The native desktop client, a fork of [Sonora](https://github.com/sonorahq/sonora) (Rust, GPUI, GPL-3.0-or-later). This is where client work happens |
| `vincentt-cmd/music-app` (private) | The backend under `supabase/` (schema, migrations, Edge Functions) and its deployment record, plus the older Tauri app |
| `vincentt-cmd/musicat-desktop` (private) | An Electron client, a fork of Liner. Older Musicat Desktop builds must keep working against the backend |
| `musicat-lyrics-prototype` (local only) | Lyrics worker prototype and a local stack; not on GitHub |

## Runtime

```
 native client ─┐                     ┌─ PostgREST ── PostgreSQL 17 (row-level security)
 Desktop ───────┼── account token ────┼─ Edge Functions (Deno): media, artists, tags, cover, popular, backup
 Tauri app ─────┘                     └─ Supabase Auth
        │
        └── signed URL ── Cloudflare R2 (originals, streaming copies, covers)
```

- **Identity and data.** Supabase Auth and PostgreSQL
  ([0001](decisions/0001-supabase-postgres-system-of-record.md)). Only the owner adds, edits or
  deletes a song.
- **Song sharing.** Every song is shared with signed-in listeners (music-app #14):
  `tracks.shared` defaults to true and a trigger and check keep it true, so an older client that
  writes `shared = false` still succeeds. The read policy is still `shared or is_owner()`.
  Signed-out callers see nothing. Checks that still read `shared`, such as the removal log and
  outside-lookup consent, now treat every song as shared. Playlist privacy is separate
  (`playlists.shared`), and each account keeps its own library, history and preferences.
- **Playback.** By upload UUID, through the `media` function, to a signed R2 URL
  ([0002](decisions/0002-r2-media-and-exact-recording-playback.md)), at the listener's chosen
  quality (Opus copies or the original).
- **Artists.** The `artists` function keeps Musicat-owned artist profiles enriched from free
  sources, with owner corrections first. See the [roadmap](ROADMAP.md#artist-profiles).
- **Lyrics.** One Musicat response per recording, from `track_lyrics` and `lyrics_candidates`.
  A queue in Postgres (`lyrics_jobs`) drives lookups
  ([0007](decisions/0007-background-workers.md)). See [research/lyrics/](research/lyrics/).
- **Search.** No server-side search exists. The client downloads the listing it may see and
  matches it in memory ([0004](decisions/0004-library-search-engine.md)).

## The native client

The crate layout and dependency rules are in [AGENTS.md](../AGENTS.md). Musicat's part:

| Place | What it does |
|---|---|
| `crates/musicat` | The Musicat provider: sign-in and invites, the listing, playback through `engine::Fetch`, uploads, artists, lyrics, radio, likes and playlists |
| `crates/music` | `MusicProvider`, `MusicApi` and the optional features every provider implements; `vault.rs` keeps played and downloaded tracks encrypted on disk |
| `crates/state/src/search.rs` | The search page: Musicat results ranked first, YouTube Music in its own section below, each loading on its own |
| `crates/state/src/downloads.rs` | Downloaded songs, albums and playlists, kept per account |
| `crates/state/src/kept_pages.rs`, `artist_cache.rs` | Home, playlists and artist pages kept in `cache.sqlite` per account, shown at once and refreshed behind |
| `crates/instance` | Which Musicat this process is: folders, pipe and keychain entry named `musicat-prototype`, with debug builds as a separate `dev` instance, so it never touches an installed Sonora |
| `crates/sonora/src/main.rs` | Where providers are registered |

### Offline playback

A Musicat song that played whole is kept from the bytes that streamed, sealed in the vault on the
account's own shelf, and plays again with no request, offline included. While online, the client
asks the `media` function in the background whether it still serves that file and lets go of a
copy it no longer serves. Downloads are pins kept apart from the size-limited cache: sign-out
clears the account's cache, and downloads stay for that account. Home and previously opened
playlists also show offline, read only. See [PRIVACY.md](PRIVACY.md) for what is stored.

## Proposed, not decided

| Proposal | Record | Status |
|---|---|---|
| A dedicated search engine (Meilisearch or Typesense) | [0004](decisions/0004-library-search-engine.md) | Proposed, benchmark pending |
| Concurrent, progressive search across providers | [0005](decisions/0005-unified-search-across-providers.md) | Proposed |
| What clients hold locally and how it syncs | [0008](decisions/0008-catalogue-sync-and-local-cache.md) | Proposed |
| What makes two rows the same recording | [0009](decisions/0009-recording-identity.md) | Proposed |
| A TypeScript service on Fastify | [0006](decisions/0006-backend-runtime.md) | Deferred |
| Dedicated background workers | [0007](decisions/0007-background-workers.md) | Deferred |
| Sonora as the client base | [0003](decisions/0003-native-client-on-sonora.md) | Adopted, evidence owed |

## Rules that hold across all of it

- Exact-recording playback and stable upload UUIDs.
- No privileged search or playback bypass, and no metadata sent to a third party beyond what
  [PRIVACY.md](PRIVACY.md) and the [outbound audit](product/outbound-audit.md) describe.
- The Tauri app and older Desktop builds keep working when a backend response evolves.
- Nothing experimental is merged into `main` or deployed to production without the owner's word.

The December 7 version of this overview, with the repository state of that day, is in git history
and in the [architecture review](research/architecture-review-progress.md).

[deploy]: https://github.com/vincentt-cmd/music-app/blob/main/docs/DEPLOYMENT.md
