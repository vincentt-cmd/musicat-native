# 0002. Media on Cloudflare R2, played by stable upload ID

Status: Accepted. Recorded December 7, 2026; the choice predates this record.

## Decision

Originals, streaming copies and covers are stored on Cloudflare R2. A client plays an upload by
its UUID: the backend authorises that recording for the account and returns a signed URL for it.
Upload UUIDs never change. A retry or an expired link resolves the same upload. Live, remastered,
clean, edited and studio recordings are separate uploads and are never merged or substituted by
title.

## Why

- This is the product's promise: the listener hears the recording they picked.
- Reported from the December 6 production smoke test of the native prototype: first audio in
  about 540 to 570 ms and a seek to 5:00 in 155 ms when a ranged fetch was needed. One machine,
  one session, not a benchmark.
- Lyrics, likes and playlist entries are attached to the upload UUID, so identity has to be stable.

## Alternatives considered

- Supabase Storage for media: kept as a schema and authorisation reference only.
- Resolving playback by title and artist at play time: rejected, because it can silently play
  another cut.

## Consequences

- Search returns upload UUIDs and never re-resolves a result by its text.
- Search authorisation and playback authorisation stay separate. A search result is not
  permission to play.
- Cross-provider links between recordings are added only with verified evidence. ISRC and
  duration are evidence, not proof. Measured December 7, 2026, by read-only counts on
  production ([progress log](../research/architecture-review-progress.md#verified-and-how)):
  no upload has an ISRC yet.
