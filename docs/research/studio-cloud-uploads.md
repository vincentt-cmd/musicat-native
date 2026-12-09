# Native Studio cloud uploads

Use this reference when implementing or reviewing the owner-only FLAC uploader in Musicat Native. The first milestone is a verified staging or local album import. The owner has roughly 9,000 files ready for a later import.

> **Status, checked December 9, 2026.** This page is the December 7 reference the uploader was
> built from; the workflow below is the proposal as written then, kept unchanged. Settings → Studio →
> Manage library → Uploads was built in [musicat-native #20](https://github.com/vincentt-cmd/musicat-native/pull/20)
> (merged December 8 through the consolidation in #25), and two concurrent transfers were added in
> [musicat-native #29](https://github.com/vincentt-cmd/musicat-native/pull/29) (merged December 8);
> the code is in `crates/musicat/src/upload.rs` and `crates/views/src/screens/settings/studio.rs`.
> What #20 reports as verified, on December 7: the album import, exact copies, crash points and
> retries, and owner versus listener access, all on an isolated **local** stack, since no staging
> R2 or staging project exists. Still open as of those pull requests: the Windows Studio smoke test
> and a timed album upload (#29), resuming against production, which needs the media function from
> music-app `e68f741` deployed (not checked here), and the roughly 9,000-file production import,
> which needs separate owner approval (see "Before the full import").

## Existing Musicat behavior

Desktop exposed **Settings → Studio → Manage library → Uploads** only to the owner. It accepted files and folders, previewed embedded tags and cover art, allowed edits and duplicate review, and streamed the originals directly to R2. It checkpointed uploaded object keys, paused unfinished work after restart, and looked up already-created rows by audio key during retry. New tracks started private. These are findings from the Desktop implementation, with Native behavior and production deployment to be verified independently.

- [Desktop upload implementation](https://github.com/vincentt-cmd/musicat-desktop/commit/62c7a28d5a4a851ab5479d0946344da98ab2e780)
- [Musicat media function](https://github.com/vincentt-cmd/music-app/blob/main/supabase/functions/media/index.ts)
- [Product roadmap](product-roadmap.md)

## External source references

| Project | Pattern to borrow |
| --- | --- |
| [Koel upload service](https://github.com/koel/koel/blob/b5a0069bcc20c67ba6aff429e7c59b4db7f8c73e/resources/assets/js/services/uploadService.ts) | A dedicated duplicate review panel, retry controls, and a presign → upload → complete flow on supported storage. |
| [beets import state](https://github.com/beetbox/beets/blob/34723d89499a067a3956295efafd34ebfbd820d1/beets/importer/state.py) and [duplicate review](https://docs.beets.io/en/latest/guides/tagger.html#duplicates) | Review imports by album and record completed work. Start with Skip and Keep both for possible duplicates. |
| [MusicBrainz Picard metadata pane](https://github.com/metabrainz/picard/tree/839ce800838db027d468b35eb5f7762964359a41/picard/ui/metadatabox) | Show original and proposed library tags side by side and preview cover art. |
| [Immich bulk uploader](https://github.com/immich-app/immich/blob/main/packages/cli/src/commands/asset.ts) | Scan recursively, look for exact copies before transfer, and summarize the number and size of files to upload. |
| [Funkwhale upload specification](https://docs.funkwhale.audio/specs/upload-process/index.html) | Track a batch by ID and distinguish transferring a file from processing it into a library entry. |

These are source and design references. The comparison did not benchmark upload throughput or crash recovery.

## Proposed Native workflow

1. Let the owner select FLACs or folders. Preview tags and cover art, group files by album and disc, and show counts for ready files, possible matches, exact copies, and unreadable files. Preserve the original FLAC bytes when editing library metadata.
2. Use existing Musicat tag matching as a review signal. Include disc number in the review for multi-disc releases. Where checksums exist, exact byte matches can default to Skip. Missing checksums on older entries leave exact identity unknown. Let the owner keep alternate recordings or masters.
3. Reuse the owner-only media upload endpoint and keep uploads private on creation. Persist the account and environment associated with each queue, a stable upload identity per item, accepted object keys, and finalization state. Refresh expired links when needed. Keep credentials and signed URLs out of persisted queue data.
4. Confirm finalization is idempotent at the database boundary. Check which identity has a uniqueness constraint and ensure a retried completion resolves to the existing track ID. An interrupted single PUT may restart the current file. Completed files and completed storage steps should survive a restart. Revisit multipart if staging measurements show repeated transfer of large files is costly.

## Before the full import

- On a local or staging stack, import a multi-disc album with embedded art, an exact copy, and a distinct recording with overlapping tags. Verify stored bytes, tags, artwork, correct disc grouping, and Native playback.
- Verify the owner can upload, a listener cannot upload, and the private tracks are inaccessible to listeners.
- Interrupt during transfer, after object storage accepts the upload, and after the track row commits but before the client sees success. Restart and retry. Confirm the batch completes with one library row per approved upload and completed steps are reused where possible.
- Record the tested commit, environment, and results in the implementation PR. Get separate approval before any production deployment or production upload.
