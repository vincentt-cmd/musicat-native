# Musicat architecture

Last verified December 7, 2026. This describes what exists. Proposals are marked as such and
live in [decisions/](decisions/README.md). When this file and the code disagree, the code is
right and this file needs a fix.

> **Note, December 9, 2026.** Not reverified since December 7. Much native work has merged since
> (see GitHub), so read this as a dated overview. Goals and priorities are in
> [ROADMAP.md](ROADMAP.md); the December 7 roadmap and progress log of the architecture review are
> archived in [research/](research/architecture-review-roadmap.md).
> Later owner decisions (December 9) on unmerged pull requests: every
> upload is shared with signed-in listeners (music-app #14, musicat-native #63), replacing "private
> uploads stay private" below, and Musicat songs
> are cached and downloaded on the device (musicat-native #64).

## What Musicat is

A shared personal music library. The owner uploads recordings, friends sign in with an invite
and play them, and each upload keeps its own identity, lyrics and place in playlists.

## Repositories

| Repository | Role | State on December 7, 2026 |
|---|---|---|
| `vincentt-cmd/musicat-native` (this one) | Native desktop client, a fork of Sonora (Rust, GPUI, GPL-3.0-or-later) | `main` is the v0.52.0 fork plus CI and research docs. The Sonora sync (#5) and the welcome screen (#6) are open. |
| `vincentt-cmd/music-app` | Backend (`supabase/`: schema, Edge Functions) and the older Tauri app | `main` at `96585ee`. `lyrics-candidates` (`cc618b8`) is pushed, unmerged and reported undeployed. |
| `vincentt-cmd/musicat-desktop` | Electron client, a fork of Liner. Today's daily client. | `main` at `7908351`. Later lyrics and search work exists only in a local checkout. |
| `musicat-lyrics-prototype` (local only) | Lyrics worker prototype and the local real stack | Not on GitHub |

## Runtime

```
 native client ─┐                     ┌─ PostgREST ── PostgreSQL 17 (row-level security)
 Desktop ───────┼── account token ────┼─ Edge Functions (Deno): media, tags, cover, popular, backup
 Tauri app ─────┘                     └─ Supabase Auth
        │
        └── signed URL ── Cloudflare R2 (originals, streaming copies, covers)
```

- **Identity and data.** Supabase Auth and PostgreSQL
  ([0001](decisions/0001-supabase-postgres-system-of-record.md)). A track is readable when
  `shared or is_owner()`.
- **Playback.** By upload UUID, through the `media` function, to a signed R2 URL
  ([0002](decisions/0002-r2-media-and-exact-recording-playback.md)).
- **Lyrics.** One Musicat response per recording, from `track_lyrics` and `lyrics_candidates`.
  A queue in Postgres (`lyrics_jobs`) drives lookups
  ([0007](decisions/0007-background-workers.md)). See [research/lyrics/](research/lyrics/).
- **Search.** No server-side search exists. Each client downloads the listing it may see and
  matches it in memory ([0004](decisions/0004-library-search-engine.md)).

## The native client

The crate layout and dependency rules are in [AGENTS.md](../AGENTS.md). Musicat's part:

| Place | What it does |
|---|---|
| `crates/musicat` | The Musicat provider: sign-in, the listing, playback through `engine::Fetch`, lyrics, likes and playlists |
| `crates/music` | `MusicProvider` and `MusicApi`, the traits every provider implements |
| `crates/state/src/search.rs` | The search page's state: debounce, cancellation, partial results and ranking, for one provider at a time |
| `crates/sonora/src/main.rs` | Where providers are registered |

The prototype keeps its own profile folders, instance socket, credential entry and startup entry,
all named `musicat-prototype`, so it never touches an installed Sonora.

## Proposed, not decided

| Proposal | Record | Status |
|---|---|---|
| A dedicated search engine (Meilisearch or Typesense) | [0004](decisions/0004-library-search-engine.md) | Proposed, benchmark pending |
| Concurrent, progressive search across providers | [0005](decisions/0005-unified-search-across-providers.md) | Proposed |
| A TypeScript service on Fastify | [0006](decisions/0006-backend-runtime.md) | Deferred |
| Dedicated background workers | [0007](decisions/0007-background-workers.md) | Deferred |
| Sonora as the client base | [0003](decisions/0003-native-client-on-sonora.md) | Adopted, evidence owed |

## Rules that hold across all of it

- Exact-recording playback and stable upload UUIDs.
- Private uploads stay private. No privileged search or playback bypass, and no private metadata
  sent to a third party without opt-in.
- The Tauri app and older Desktop builds keep working when a backend response evolves.
- Nothing experimental is merged into `main` or deployed to production without the owner's word.
