# Musicat Lyrics research and handoff

December 6, 2026. This snapshot records the latest reported local results and the proposed next milestone.

## What works locally

- Prototype repository on the owner PC at `C:\Users\Owner\Documents\musicat-lyrics-prototype`. Reported checkpoints are `7707b18` for the initial prototype, `e0fd74d` for LiriQo evaluation, and `5f47155` for later matching and timing changes. The per-candidate evaluation is in `liriqo-eval.md` in that repository.
- Desktop branch `lyrics-native-timing` at local commit `e1b4338` reads TTML and uses explicit syllable or word end times. Enhanced LRC still works. Focused checks and a visual playback and seek check passed. The full suite and installer build were outside the reported check.
- The local Postgres worker found lyrics with Desktop closed, coalesced requests for the same track, recovered after a lease expired, preserved an owner correction, and kept current lyrics during provider failures.
- Live Musicat still needs a backend path that stores and serves TTML. The renderer change and prototype were reported local and unpublished.

## Verification note, December 7, 2026: saved TTML end to end

Status: **verified on the local stack** (`musicat-lyrics-prototype/local-backend/real-stack.mjs`, real local Deno and PostgREST) with music-app's unmerged `lyrics-candidates` branch. Not verified in production. No code change was needed.

- Commits tested: musicat-native `234bf22a1fd9fd7ae74e84107ed44df7cd242e1c` (`origin/main`, built unchanged into a test copy with its own profile) and music-app `cc618b8f421c0d471244bcb1194e0d308cf39b3f` (`lyrics-candidates`).
- Track: the local upload `8e657781-a3e4-4432-919a-ea9ded1b681a`, *Cowboys and Angels - Remastered* (434.7 s). Its chosen candidate is lrc.red TTML, syllable-timed, verdict `exact`, chosen by the worker.
- Path traced: the `media` function's `lyrics` action reads the `track_lyrics` choice, then `lyrics_candidates.raw`. `crates/musicat/src/lyrics.rs` asks with `v: 2` and parses `format: "ttml"` with `lyrics::ttml::parse`, which keeps every `begin` and `end`. `lrc::normalize` fills only missing ends. The lyrics panel fills each word to its own `end` (`crates/views/src/chrome/aside.rs`).
- v2 answer, read as the local listener: `status: "ready"`, `format: "ttml"`, `timing: "syllable"`, source lrc.red. The text equals the stored candidate byte for byte (20,210 characters, 378 `begin` and 378 `end` attributes).
- Legacy answer (no `v`, what the Tauri client in music-app `src/lib/cloud.ts` reads): only the keys `lyrics` and `source`. `lyrics` is a 49-line LRC string with no TTML, and `source` is `lrcred`.
- Native read, windowless `crates/musicat/examples/flow.rs` with a seek to 150 s: the seek took 1 ms; the lyrics arrived as synced TTML, 49 lines all with word times, in 21 ms. The active line at 150 s started at 147.83 s, as in the TTML.
- Seek in the window, with timings from the stored TTML: the line holding “say?” runs from 2:27.834 to 2:32.623. Its final span runs from 2:30.125 to 2:32.623, and the next line begins at 2:39.540.
  - At 2:31 (window capture after seeking to 2:29), the fill was inside “say?”.
  - At 2:33, after that end, the line was drawn as sung and the instrumental-break marker was active. The fill did not continue through the 6.9-second pause.
  - The CLI reports position in whole seconds, so both capture times are accurate to about a second.
- The stored source's own end for “say?” is 152.623 s. That matches the 152.6-second alternate in the benchmark table below, not the prototype's 150.9-second estimate.
- Pending: audible alignment, since nobody checked by ear whether the words match the singing; production deployment of `lyrics-candidates`, because production's `media` was last recorded on December 6 as v17, music-app `4a07965`, and was not rechecked here; and the full `cargo test` and installer build.

## What the benchmark tells us

| Result | Evidence and limits |
|---|---|
| Fast first lyrics | LRCLIB returned lyrics for all eight shared recordings in the evaluated set, under a second in that run. The set is small. |
| Timing upgrades | LiriQo returned a finer-timed, metadata-matched candidate on 8 of 8 shared tracks and improved on Paxsenix/BiniLyrics timing or coverage on 7 of 8. It added no new lyrics beyond LRCLIB on that sample. Lookups took roughly 9–15 seconds. |
| Wrong recording | LiriQo's top result was the wrong cut on 4 of 8. Examples include Bedroom Session vs studio and album vs edit. Evaluate the returned candidates independently. |
| Shared provenance | Kuwo, QQ Music, and KuGou returned identical timing in the test. Count overlapping datasets once when measuring unique gains. |
| Timing by ear | Zero candidates were verified by listening in the reported benchmark. Duration and version evidence support a match, and playback screenshots prove renderer behavior. Audible alignment and disputed words remain open. |
| End times | Enhanced LRC lacks explicit ends on this path, causing the last syllable to keep filling into silence. TTML fixes the rendering mechanism. The prototype's short-ending repair is a heuristic. Compare the repaired 150.9-second end (a prototype estimate, not a source time) with the 152.6-second alternate for “say?” in the 435-second album cut of *Cowboys and Angels*. |

## Sources and what to borrow

- **LRCLIB and lrc.red** are first-lookup candidates. LRCLIB matches metadata and duration. lrc.red supports ISRC lookup and TTML where available. Check LRCLIB's richer Lyricsfile field separately from the line-only lookup used in the prototype. Give LRCLIB a real public contact, and preserve the linked credit required by lrc.red.
- **LiriQo** is the hosted background benchmark. Use individual candidates, source attribution, and actual native timing. The public repository contains the parser and docs. The server code was not found.
- **LyricsPlus** is the strongest server code reference inspected. Borrow a canonical timed representation, per-provider outcomes, shared in-flight work, and separate handling for genuine misses and provider failures. Its fuzzy metadata score is useful for candidate discovery. Musicat's stricter recording checks should make the final selection.
- **Syncanto** documents useful provider interfaces. Its manager picks the first usable result and exports a flat line representation. Its Apple-catalog adapter gets lyrics through Paxsenix and can discard native spans during conversion.
- **Other benchmarks** include Better Lyrics, the AMLL TTML DB, Unison with documented access, and direct lrc.red. `syncedlyrics` is useful as a provider-by-provider comparison. Multiplatform Lyric Downloader is a reference for album batching and retrying misses.

The session verified or documented lookup conditions for LRCLIB and LiriQo, subject to their request rules. Durable storage and display rights for the relevant returned lyrics remain unverified. Paxsenix and BiniLyrics remain evaluation-only in the prototype. Evaluate Musixmatch or LyricFind through official access if a licensed path is needed. Repo licenses apply to code. Keep provider credentials, raw lyrics payloads, and private-track metadata out of shared reports and commits.

## Next local milestone

1. Connect the real Musicat backend to the native renderer. Store provenance and original timing for candidates eligible for storage and serve TTML through a versioned response. Preserve the Tauri and older Desktop response path.
2. Connect upload discovery and on-demand requests to one durable queue. A saved result should display immediately. Prioritize a pending lookup when Lyrics opens. External lookup of private uploads requires explicit opt-in.
3. Benchmark LyricsPlus, LiriQo and LRCLIB on the album/edit pair of *Cowboys and Angels*, *1999* and *Ceilings* against their Bedroom Session versions, and a few genuine misses. Record provider, cut, actual timing granularity, measured latency, and unique improvement. Check first vocal, middle and final phrase by ear, or record exact timestamps for a manual check.
4. Test the full workflow locally. Import an album, quit Desktop, let the worker finish, then reopen and play. Verify a wrong-cut rejection, manual override, provider outage, lease recovery, and last-syllable end after a seek. Run focused checks while iterating and one final validation.
5. Report the branch, commit IDs, benchmark evidence, and what needs review before deployment. Keep production and external distribution outside the overnight prototype scope.

For Claude and Codex collaboration, exchange a branch or reviewable diff. The Windows prototype was reported local-only. A private remote is optional if code review is easier there.

## References

- [LyricsPlus architecture](https://github.com/ibratabian17/LyricsPlus/blob/gelato/docs/architecture.md)
- [LyricsPlus matching code](https://github.com/ibratabian17/LyricsPlus/blob/gelato/internal/similarity/similarity.go)
- [LiriQo API](https://github.com/AlFarrizi-Studio/LiriQo#api-reference) and [terms](https://github.com/AlFarrizi-Studio/LiriQo/blob/main/TERMS_OF_SERVICE.md)
- [Syncanto](https://github.com/alfzcore/Syncanto)
- [LRCLIB API](https://lrclib.net/docs) and [lrc.red API](https://lrc.red/api)
- [Better Lyrics API](https://docs.betterlyrics.org/docs/providers) and [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db)
