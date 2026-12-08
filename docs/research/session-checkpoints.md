# Musicat — cross-session implementation checkpoints

December 7, 2026. Recovered from prior session reports, not independently re-run. Check current branches and deployment state before acting. Historical reports can conflict with later work.

## Native migration and release
- Native prototype commits reported: `6a2d6f9`, `3c754ed`. Isolated Musicat profiles and credentials; local sign-in, restore, search, exact-upload playback, seek and TTML rendering passed.
- Later production session reported likes, playlists and on-demand lyrics passing. Direct-insert fallback worked after `add_playlist_item` returned 404. Reorder was not verified (simulated drag); test listener restored to zero likes and playlists.
- PR #6 was reported stacked on upstream-sync (#5); origin vincentt-cmd/musicat-native, upstream sonorahq/sonora push disabled. Fast-forward f0d2c7a0..f1bf42a4 reported; CI result not recovered. Preserve upstream history and verify current PRs, CI, installer artifacts and packaged invite redemption before release.
- Benchmark native/Electron/Tauri options on identical hardware: cold start, idle memory, first audio, fullscreen lyrics CPU, seek, transitions. Historical roadmap's stack choice predates native migration. BitChord and AMLL are rendering references, Nuclear provider boundaries, LyricsPlus server orchestration. No comparative performance superiority established.

## Lyrics follow-up
- Later fix reported prototype commit `1c048555f86d4be26c643aab3309045ddee051ef` and backend `cc618b8f421c0d471244bcb1194e0d308cf39b3f`: pending/ready/none, read-only recheck, bounded retries; local checks passed, backend deployment required at the time.
- Historical 65-track pilot: Kuwo added first lyrics for Coffee (Live in London), finer timing for four, Spin Again changed from questionable syllable timing to plain text. Verify by ear before adoption. Keep the original baseline and distinct eight-track LiriQo benchmark.
- Historical production Media v17 ran LRCLIB, lrc.red and KuGou; automatic queue actions, upload trigger, backfill and schedule were off in that snapshot. Verify current deployment instead of treating this as live state.
- See [prototype handoff](lyrics/prototype-handoff.md), [product plan](lyrics/product-plan.md) and [provider integrations](lyrics/provider-integrations.md). Attribution obligations take precedence over historical UI preferences.

## Requests and cloud inbox
- Existing Supabase public.song_requests uses request UUID, user_id, title, artist, note, status, created_at, resolved_at. The client inserts through requests.add(), waits for confirmation, and refreshes. Desired UI confirmation: Requested.
- Realtime publication was enabled and a signed-in Python listener subscribed successfully. RLS applies to ordinary users; privileged worker credentials must stay server-side.
- Mornye Docker prototype on a Linux VM responded locally on port 8000; Qobuz retrieval succeeded in a test, but earlier provider failures and a download link that opened nothing were reported. Delivery to the Musicat inbox was not verified.
- Proposed workflow: durable request processing, resolve exact recording, authorized acquisition/import, attach resulting upload to original request UUID, retry failures, review ambiguous matches; no production automation established. Use authorized content and respect provider terms and limits. Do not attempt to evade access restrictions.
- Preserve database and R2 media separately, owner CLI restore, verify backup deployment and mixed-source playlist migration. See engineering notes.

## Scope
These are recovered findings and proposals, not a complete conversation archive or current-state audit. No secrets, private account details or raw lyric payloads included.
