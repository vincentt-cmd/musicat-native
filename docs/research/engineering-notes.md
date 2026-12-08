# Musicat engineering notes

Session snapshot, December 6, 2026. Local test outcomes and commit IDs below come from the session’s implementation reports. Confirm branch state before building or deploying.

## Product direction

Musicat Desktop is the listener app and the eventual home for owner tools. Its strengths are a shared personal library, exact-recording playback for uploads, rich lyrics, and requests that help friends fill library gaps. Use Musicat sign-in as the primary path. Keep the old Tauri app as a rollout fallback. Its repository still contains the backend and backup restore tools. The website is parked. The friends rollout is paused pending the desired branding and release checks.

## Stack decision

| Responsibility | Direction |
|---|---|
| Identity and account data | Keep Supabase Auth and Postgres. Use row-level permissions for owner-only operations and private tracks. |
| Listen Together | Keep the Musicat session membership rules and private Realtime channels. Keep the existing account and role behavior. |
| Files and playback | Keep originals, streaming copies, and covers on Cloudflare R2. Authorize the recording in Musicat and return a signed URL for direct playback. |
| API | Start with a versioned Musicat lyrics response on the existing TypeScript backend. Document its input, timing format, credits, access rules, and errors. Keep the legacy response usable by Tauri and older Desktop builds. |
| Background work | Keep the durable job queue in Postgres and use the existing scheduled-worker model. Consider a standalone TypeScript worker when real measurements show longer jobs need it. |
| Search | Start with Postgres for uploads. Show Musicat library matches promptly and let external results arrive independently. |

Supabase Storage is a reference for schemas, OpenAPI, and authorization. Navidrome is a reference for sharing playback rules across API routes. ListenBrainz is a reference for separating listening history, temporary activity, and recommendations. These are architecture references for the current stack.

## Playback and extensibility

Musicat's upload resolver uses the selected upload ID and keeps playback on the corresponding R2 recording. It already supports preload, cached audio, and signed-link recovery. The current SoundCloud failure path can search YouTube for a stand-in. If exact source selection becomes a product rule for external tracks, make that substitute an explicit listener choice.

Nuclear has a well-defined provider interface and active source selection per capability. Borrow that boundary when provider additions start touching too much player code. Bundle Musicat's intended sources for a direct sign-in-to-play flow. Benchmark cold start, warm start, next-track transitions and recovery before claiming a speed advantage over Liner or Nuclear.

Keep existing upload IDs stable. Introduce verified cross-provider recording links when a concrete feature such as shared playback needs them. Treat live, remastered, clean, edited, and studio recordings as distinct unless the evidence supports the link.

2026-12-07, Musicat Native unified playback, first slice (branch `feat/unified-playback-youtube`): a YouTube Music search result is a `TrackId::Outside` holding the service kind and the video ID, apart from the account's `TrackId::Provider` upload IDs. `state::Playback` routes by that type to one of three engines: the account's (uploads by UUID), the local one (files, stations) and a lazily built YouTube guest engine wrapped by `music::outside::route`, which hands the engine the exact video ID and turns its sign-in, plan and network refusals into a failure of that one song. A failed song is skipped with a toast naming it, and Find another version stays a search the listener picks from. `Shelf::of_track` answers `None` for an outside song, so favorites, playlists, radio seeds, play reports and song pages never send its ID to Musicat. The Also search YouTube Music setting (renamed Search and play from YouTube Music on 2026-12-08) also gates new loads, preloads and paused holds; 2026-12-08 added a recheck when a debounced load is dispatched and lets go of whatever the guest engine lined up when the switch turns off. Not yet: saved mixed-source playlists and account-picker changes.

## Release notes to carry forward

- Stage 6 maintenance has automated checks and a read-only smoke test. Live backfills, delete and duplicate merging on disposable tracks were still follow-ups.
- The friends release remains paused. The session identified a real Desktop invite redemption and the packaged build as checks to run before sharing.
- The mixed-source playlists migration and updated backup function were reported pending live deployment. Verify their status before relying on either in production.
- Backups cover database records. Preserve R2 audio and covers separately. Restore remains an owner-side CLI operation using database credentials outside Desktop.

## References

- [Musicat media function](https://github.com/vincentt-cmd/music-app/blob/main/supabase/functions/media/index.ts)
- [Musicat player resolver](https://github.com/vincentt-cmd/musicat-desktop/blob/main/src/features/player/engine/streamResolver.ts)
- [Nuclear provider registry](https://github.com/nukeop/nuclear/blob/master/packages/player/src/services/providersHost.ts)
- [Supabase Storage](https://github.com/supabase/storage)
- [Navidrome](https://github.com/navidrome/navidrome)
- [ListenBrainz architecture](https://listenbrainz.readthedocs.io/en/latest/developers/architecture.html)
