# 0003. The desktop client is built on Sonora (Rust and GPUI)

Status: Adopted, evidence owed. Recorded December 7, 2026.

## Decision

New desktop work happens in this repository, a fork of Sonora with a `crates/musicat` provider.
Musicat Desktop (Electron, a fork of Liner) stays usable as the current daily client and the
Tauri app as a fallback until the native client covers what they do.

## Evidence

- Reported, not re-run: sign-in, session restore, library listing, exact-upload playback, seek,
  TTML lyrics, likes and playlists work in the prototype against production.
- Read from code: Sonora already supplies a provider trait (`music::MusicProvider`,
  `music::MusicApi`), one playback engine, lyrics parsing and ranking, and a search page with
  debounce, cancellation and partial results.
- Not measured: the December 6 roadmap asked for cold start, idle memory, time to first audio,
  CPU during fullscreen lyrics, seek and track transitions on the same machine for Electron,
  Tauri and native. That comparison was never run. No claim that the native client is faster or
  lighter is supported yet.

## Alternatives considered

- Keep improving the Electron client: the shortest path, and it has the richer Musicat feature
  set today (requests, inbox, owner tools, karaoke rendering).
- Port the React UI to Tauri: reuses the UI, replaces the shell.

## Costs to keep in view

- Sonora is GPL-3.0-or-later, so Musicat Native is too.
- Upstream moves fast. The first sync merged 57 commits and touched 288 files.
- Owner tools, requests, the inbox and Listen Together do not exist in the native client yet.

## What would close this record

The same-machine comparison above, plus a list of Desktop features the native client must match
before friends receive it. Until then this is a direction, not a proven choice.
