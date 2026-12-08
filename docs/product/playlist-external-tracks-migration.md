# Playlist external tracks migration: review and rollout

Dated 2026-12-08, for Native #45 (YouTube Music songs in Musicat playlists). The owner approved the
file below, and it was applied to production on 2026-12-08: see the rollout record at the end.

## The file

| | |
|---|---|
| Path | `musicat/supabase/playlist_external_tracks.sql` in the Musicat Desktop repository |
| Last changed in | Desktop commit `ec2f424` ("Musicat playlists: per-playlist song text, locked adds, strict reorder") |
| SHA-256 | `3f53967588ad9f675aea1add069a2a9a6851badaeb0a95e05b7bbafa48851c94` (identical in the `duplicates-no-merge` and `dependabot-security-only` worktrees) |
| Migration name it asks for | `musicat_desktop_playlist_external_tracks` |
| Header | "NOT APPLIED: for review first" |
| Production on 2026-12-08 | Not recorded in the migration list. A read-only catalog query found no `external_tracks`, no `playlist_external_tracks`, and neither function. |

Native needs no other backend change. It calls only the objects below, and before the migration it
falls back to the uploads-only behaviour it has today.

## What it changes

New:

- `external_tracks (id, provider, provider_id, created_at)` holds identity only.
  - `provider` is `youtube` or `soundcloud`. `provider_id` is checked: 11 characters `[A-Za-z0-9_-]` for YouTube, digits for SoundCloud. It is unique per provider.
  - Every signed-in account may read rows and insert them. Nobody may update or delete them.
- `playlist_external_tracks (playlist_id, external_track_id, position, added_at, added_by, title, artists, artist_list, album, duration_ms, cover_url, explicit)`.
  - The key is `(playlist_id, external_track_id)`, so a song is in a playlist once, as uploads are.
  - Text is checked for length and control characters. `cover_url` is limited to YouTube, Google, SoundCloud and Liner image hosts.
  - Its policies mirror `playlist_tracks`: read when the playlist is readable, change your own playlists, and on collaborative playlists add and reorder, removing only your own songs. A restrictive policy requires `added_by = auth.uid()`.
  - Grants: select, insert and delete, plus update of `position` only.
- `add_playlist_item(p_playlist uuid, p_item jsonb) returns text`. It runs as the caller (security invoker) and appends after the last song of both tables under a per-playlist advisory lock. It returns `added` or `already`.
- `reorder_playlist_items(p_playlist uuid, p_items jsonb) returns integer`. It also runs as the caller and writes one order for both tables. It refuses with 22023 for a malformed or repeated list, 42501 when not allowed, and 40001 for a stale list.
- `playlist_holds_upload(uuid, uuid)` is a security-definer helper for the policy below.
- `playlist_items_lock_trigger()` is the trigger function on both tables. It takes the same per-playlist lock on every insert, delete and re-pointing.

Changed behaviour of existing objects:

- **New restrictive insert policy on `playlist_tracks`:** "only uploads the adder sees". A listener can no longer insert an upload they cannot read. Rows already there are untouched, and an upsert of a row already in the playlist still passes, which is how the apps reorder.
- **New trigger `playlist_tracks_lock_items` on `playlist_tracks`:** inserts and deletes from every app now wait for the playlist's lock. Rows are written exactly as before.

Nothing existing is renamed, retyped, re-keyed or removed. Clients that never read the new tables
(Tauri, Desktop builds without the feature, Native before #45) keep working.

## Evidence

Executed SQL, PGlite (Postgres 17, in-memory):
- Base: the playlist, track and profile rules of music-app `supabase/schema.sql` at `origin/main` `7f9fc0b`.
- Migration: applied as-is.
- Result: 8 cases passed, covering:
  - appends across both tables, and repeats answering `already`;
  - the adder's text and `added_by` kept;
  - mixed reorder, and the 40001 and 22023 refusals;
  - id, title and cover checks;
  - private uploads and unreadable playlists refused for listeners;
  - RLS visibility;
  - collaborator removal limited to their own songs;
  - the uploads-only upsert reorder.

Executed REST, PostgREST 16.7 against a throwaway Postgres 17.12:
- Set-up:
  - Supabase-style `authenticator`, `anon` and `authenticated` roles, and Supabase's `auth.uid()`;
  - the same base, plus production's `playlist_tracks_keep_identity` trigger copied as-is from the live project;
  - Native #45's exact paths, queries, `Prefer` headers and bodies, sent with HS256 tokens for `authenticated`.
- Before the migration, Native reads each of these as "no playlist update", and the uploads-only add and delete still work:

| Request | Answer |
|---|---|
| Playlists with both counts | 400 `PGRST200` |
| External listing | 404 `PGRST205` |
| `rpc/add_playlist_item` | 404 `PGRST202` |
| `rpc/reorder_playlist_items` | 404 `PGRST202` |
| `external_tracks` lookup | 404 `PGRST205` |

- Applied but not reloaded: `rpc/add_playlist_item` still answered 404 `PGRST202` until `notify pgrst, 'reload schema'`.
- After the reload:

| Request | Answer |
|---|---|
| Add a video with Native's body | 200 `"added"`, then 200 `"already"` |
| Add an upload through the RPC | 200 `"added"` |
| Counts | 3 |
| External listing | 200, with `external_tracks` embedded as one object `{provider, provider_id}` carrying the exact video id. This response is pinned verbatim in `crates/musicat/src/collection.rs` tests. |
| Mixed reorder | 200 `3` |
| Stale reorder | 500 `40001` |
| Foreign cover host | 400 `23514` |
| Listener adding to a private playlist | 500 `P0002` |
| Listener reading it | `[]` |
| `external_tracks` lookup | 200 |
| Delete with `return=representation` | 200 `[{external_track_id}]` |
| Uploads-only upsert reorder under keep-identity | 200, order written |

Native reads `code` from any non-success body, so 400, 404 and 500 are handled alike.

Read-only facts from production, 2026-12-08:
- the event triggers `pgrst_ddl_watch` and `pgrst_drop_watch` are installed, so PostgREST reloads its schema after DDL by itself;
- the `playlists` and `playlist_tracks` policies match the base above;
- the one extra object, `playlist_tracks_keep_identity`, was included in the REST check.

Not executed:
- Supabase's own gateway: Kong, GoTrue tokens and the `/rest/v1` prefix.
- Production's full schema beyond the objects above.
- Load or lock contention.
- Visual evidence for #45. It is blocked; the PR comment gives the reasons.

## Recommended rollout

1. **Approve** this file at the SHA-256 above, including the two behaviour changes to `playlist_tracks`.
2. **Back up** with the existing owner backup. The backup and restore tables already list `external_tracks` and `playlist_external_tracks` as optional.
3. **Apply** in a quiet window, through the Supabase migration tool, under the name `musicat_desktop_playlist_external_tracks`. Neither Native nor the old apps need to stop.
4. **Confirm the reload.** `pgrst_ddl_watch` should do it by itself. If `rpc/add_playlist_item` still answers `PGRST202`, run `notify pgrst, 'reload schema'`.
5. **Smoke test with a throwaway account**, never the owner's library:
   - make a private playlist;
   - add an upload, a YouTube song, then another upload;
   - reopen it and check the order and the exact video id;
   - reorder it, then remove the video and undo the removal;
   - delete the playlist.
6. **Restart or sign in again on each Native session.** A session that asked before the migration remembers "missing" until then, and hides the YouTube menu item.
7. **Capture #45's screenshots** from that throwaway account: the menu, the playlist row and its Remove item, the save dialog, and the partial-create warning.

The order against Native #45's merge does not matter. #45 works on either side of the migration.

## Rollback

Executed on the throwaway REST database above, not on production. Afterwards:
- the two tables and four functions are gone;
- the five original `playlist_tracks` policies and every upload entry remain;
- Native's requests answer `PGRST202` and `PGRST200` again.

It drops every saved YouTube or SoundCloud playlist entry, so back up first:

```sql
drop function if exists public.add_playlist_item(uuid, jsonb);
drop function if exists public.reorder_playlist_items(uuid, jsonb);
drop trigger if exists playlist_tracks_lock_items on public.playlist_tracks;
drop policy if exists "playlist tracks: only uploads the adder sees" on public.playlist_tracks;
drop table if exists public.playlist_external_tracks;
drop table if exists public.external_tracks;
drop function if exists public.playlist_holds_upload(uuid, uuid);
drop function if exists public.playlist_items_lock_trigger();
```

After a rollback, Native #45 sees the relations missing again and returns to uploads only. Desktop
builds that write external songs would start failing, so roll those back first.

## Production rollout record (2026-12-08)

Approved by the owner for this file at the SHA-256 above. The approval covered the migration and a
scoped smoke test, not merging #45 or an installer release.

| Step | Result |
|---|---|
| Project | `wtigwkhdtrltuvcqoegw` ("Musicat") |
| Not applied before | Absent from `supabase_migrations.schema_migrations`; no new table, function or policy in the catalog |
| Backup | Owner backup through the deployed `backup` function, 22:39Z: `musicat-backup-2026-12-08T22-39-03-551Z.json`, 31,337,515 bytes, SHA-256 `69f43c42f7c84a346be42aa08d566fb0a07159d9a6ec23899e9680f9cc1fa141`. Its counts match the live tables (11356 tracks, 3 playlists, 3 playlist entries, 4 accounts). The project is on the free plan, so there are no platform backups. |
| Payload check | Before applying, the server computed the SHA-256 of the exact text sent: `3f539675…c94`, 20042 bytes |
| Applied | `apply_migration`, name `musicat_desktop_playlist_external_tracks`, version `20261208224728`. The stored statement hashes to the same `3f539675…c94`. |
| Objects | 2 tables, 4 functions, 6 + 2 policies on the new tables, the restrictive upload policy, 2 lock triggers. Existing data counts are unchanged. |
| Schema reload | Automatic (`pgrst_ddl_watch`). The first gateway request afterwards, the playlist listing with both counts, answered 200. No manual `notify pgrst`. |

Live gateway smoke test, as the owner: Native's exact paths, queries, `Prefer` headers and bodies,
against one temporary private playlist (owner only, neither shared nor collaborative). It used two of
the owner's shared uploads and YouTube video `dQw4w9WgXcQ`.

- Adding an upload, the video, then another upload gives `added` three times; adding the video again gives `already`.
- Reopening shows 2 upload and 1 external entries. The embed answers `{provider: "youtube", provider_id: "dQw4w9WgXcQ"}`, the title, cover and duration are kept, and the order is upload, video, upload.
- `reorder_playlist_items` puts the video first. A stale list is refused with `40001` (HTTP 500, read by Native from the body) and changes nothing.
- A cover from an unknown host is refused with `23514`.
- Removing the video through Native's `external_tracks` lookup and `DELETE … return=representation` works.
- Undo re-adds the video and restores its place, with the saved title.
- Removing an upload works.
- Native's own delete removed the test playlist, and no rows remained for it in either table.

After the test the database holds 3 playlists, 3 playlist entries and 11356 tracks, as before, and the
uploads used were not modified. Existing playlists, uploads and sharing flags were not touched.

Residue: one `external_tracks` identity row for `youtube:dQw4w9WgXcQ`. It holds no text and, by
design, nobody is granted delete on it. It was left in place.

Not done:
- **#45 screenshots.** The debug build of `2faf3216` was built, but another session's debug Musicat was
  running and relaunching, and it held the debug instance pipe `musicat-prototype-dev.sock`. Both
  launches of the #45 build were handed to that instance and exited. The temporary capture playlist was
  deleted, and the installed app (0.52.0) was never stopped.
- **Collaborator and listener accounts.** These paths were tested only on the disposable databases above,
  not live.
- **Running Native sessions** need a restart to pick up the new objects (step 6 above).
