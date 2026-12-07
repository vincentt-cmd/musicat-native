# Musicat — Lyrics provider research handoff

Snapshot: December 7, 2026. This document consolidates the preceding Musicat research conversation, not a new live audit. Endpoint examples and repository claims must be rechecked before implementation; no live provider tests were performed in this handoff.

## Existing project direction

Keep the TypeScript backend, Supabase/Postgres durable worker, recording-specific IDs, and native TTML desktop renderer. Preserve old client compatibility, original timing boundaries, provenance, owner corrections, and existing lyrics during outages. Private uploads require explicit opt-in before external lookup. Do not deploy experimental adapters or persist lyrics without appropriate rights.

## Benchmark evidence from existing prototype

- Eight shared recordings: LRCLIB found lyrics for 8/8 in under a second in the reported run.
- LiriQo returned finer-timed metadata-matched candidates for 8/8; improved timing or coverage over PaxSenix/BiniLyrics for 7/8; added 0/8 songs over LRCLIB. Lookups roughly 9–15 seconds.
- LiriQo top candidate was wrong cut on 4/8. Inspect individual candidates, distinguish studio/live/edit/remaster versions.
- Kuwo, QQ and KuGou returned identical timing on the sample; count shared provenance once.
- No audible alignment verification was completed. TTML explicit ends work locally; production backend integration remains unverified.

## Provider integration matrix

The following methods were reported in earlier research. Public documentation and source links are starting points; exact routes, schemas, authentication, terms and current branch contents need revalidation. Unofficial adapters are research references, not permission to access restricted endpoints.

| Provider | Lookup / integration method | Format and caveats | Reference |
|---|---|---|---|
| LRCLIB | GET https://lrclib.net/api/get with track_name, artist_name, album_name, duration (seconds); /api/search and /api/get/{id} | LRC/plain; investigate hasWordSync and lyricsfile YAML; identify app, check registration and limits | https://lrclib.net/docs |
| lrc.red | Prior research reports /s/{isrc}.json and /search.json?q=...; fetch advertised TTML/LRC/YAML URLs | ISRC and duration validation, identifying User-Agent, linked attribution; verify exact paths | https://lrc.red/api |
| Unison | Reported GET https://unison.betterlyrics.org/lyrics with isrc, v, song, artist, album, duration; /lyrics/search | TTML, contributor attribution, ETag caching; database dump reportedly ODbL, separate lyric rights | https://docs.betterlyrics.org/unison ; https://github.com/better-lyrics/unison |
| Better Lyrics | Reported https://api.betterlyrics.org/{ttml,qq,kugou}/getLyrics with s,a,al,d | TTML/QRC/LRC; TTML cache misses may require key; QQ and KuGou upstream overlap | https://docs.betterlyrics.org/reference/get-lyrics ; https://api.betterlyrics.org/openapi.json |
| LiriQo | Reported GET https://api.liriqo-alfarrizi.my.id/v1/lyrics with title,artist,album,duration,isrc,full=1 or fast=1 | Unified timed candidates; evaluate all individually; stable client ID and honest UA per current terms (reported Jan 7 2027 requirement); verify exact schema | https://github.com/AlFarrizi-Studio/LiriQo |
| LyricsPlus | Gelato backend /v1/lyrics/get, /v2/lyrics/get, /v1/ttml/get, /v1/raw/get, /v1/songlist/search, /v1/metadata/get; reported title,artist,album,duration,isrc,platformId,source | Canonical timed data, raw and TTML; verify route parameters against current source | https://github.com/ibratabian17/LyricsPlus/blob/gelato/docs/endpoints.md |
| AMLL | Community TTML DB and separate Rust HTTP server; generate client from current OpenAPI | TTML; investigate coverage, attribution and storage rights | https://github.com/amll-dev/amll-ttml-db ; https://github.com/amll-dev/amll-ttml-api ; https://amll.dev/api/ttml/openapi.yaml |
| NetEase | Catalog search -> recording ID -> get_lyrics; LDDC NEAPI unofficial EAPI reference | yrc preferred over lrc, tlyric, romalrc; absolute millisecond units | https://github.com/chenmozhijin/LDDC/blob/main/LDDC/core/api/lyrics/ne.py |
| QQ Music | Catalog ID -> lyrics, translations and romanization; documented aggregator alternative Better Lyrics QQ | QRC XML and timed words; direct access unofficial; Musid-DLI QRC decoding reportedly incomplete | https://github.com/chenmozhijin/LDDC/blob/main/LDDC/core/api/lyrics/qm.py |
| KuGou | Catalog search -> lyric candidate selection -> payload retrieval and decoding | KRC line-relative word offsets; some aggregators only return LRC | https://github.com/chenmozhijin/LDDC/blob/main/LDDC/core/api/lyrics/kg.py |
| Kuwo | Catalog ID -> encoded lyrics -> GB18030/LRCX processing | Musid-DLI reportedly fixture-verified, not live verified | https://github.com/emoeem/musid-dli |
| Migu | Catalog search -> recording resolution -> MRC processing with LRC/TRC fallback | Fine timing; translation alignment; implementation evidence only | https://github.com/emoeem/musid-dli |
| PetitLyrics | Metadata lookup -> WSY/XML retrieval | Japanese character timing; unofficial app-specific interface; authorization unresolved | https://github.com/ranokay/navidrome-better-lyrics-plugin |
| Apple Music | Subscription-authenticated unofficial adapter reported in Navidrome plugin; mirrors or community TTML alternatives | No verified general-purpose official timed-lyrics retrieval API; subscription is not redistribution permission | https://github.com/J0R6IT0/navidrome-lyrics-plugin |
| YouTube Music | Search recording -> resolve video and lyrics tab -> retrieve text | Mainly plain/line fallback; unofficial client interface | https://github.com/ranokay/navidrome-better-lyrics-plugin |
| Musixmatch | Official https://api.musixmatch.com/ws/1.1/ methods track.search, track.get, track.lyrics.get, track.subtitle.get | API key and licensing agreement; timing/full-text access plan-dependent | https://developer.musixmatch.com/ |
| LyricFind | Official commercial licensing path; not audited | Request access and permitted formats/storage terms | https://www.lyricfind.com/ |

## Source code and architecture references

- LyricsPlus: strongest inspectable backend in prior research; canonical representation, coalesced requests, provider outcomes and fuzzy matching. https://github.com/ibratabian17/LyricsPlus/blob/gelato/docs/architecture.md
- LiriQo: strong timing acquisition benchmark; public JS parser (package reportedly MIT, verify root license); private server implementation not found. https://github.com/AlFarrizi-Studio/LiriQo/tree/main/lyrics-parser
- LyricsDB: promising documented Node/Postgres self-hostable system with concurrent lookup, scoring, corrections, caching, SSE and S3-compatible storage; not audited or benchmarked. https://github.com/Anson10124/LyricsDB
- LDDC: Python provider and format research; GPL-3.0 reported; study license before code reuse. https://github.com/chenmozhijin/LDDC
- Navidrome Better Lyrics Plugin: provider catalogue, dependencies and tests. https://github.com/ranokay/navidrome-better-lyrics-plugin
- ArchiveTune lyrics: modular Kotlin adapters, including lrcred, unison, betterlyrics, kugou. https://github.com/rukamori/lyrics
- Syncanto: TypeScript interfaces; first usable result and flat line export may lose native spans. https://github.com/alfzcore/Syncanto
- BitChord: client rendering, background vocals, animation and provider settings; exact adapter files were not successfully audited. https://github.com/kushagrasinghx/BitChord
- AMLL: renderer and community TTML ecosystem. https://github.com/amll-dev

## Provenance and timing

Reported dependencies (verify against current implementations): BiniLyrics -> lrc.red; Lyrically -> PaxSenix; Better Lyrics Portato -> QQ; Legato -> KuGou. Do not count different wrappers as independent datasets. Preserve upstream and intermediary identities.

Formats to support: TTML (explicit span starts/ends, vocals), Lyricsfile YAML, LRC/enhanced LRC, YRC (absolute milliseconds), QRC (word timing in XML), KRC (line-relative offsets), LRCX, MRC, WSY. Keep original payload only where permitted. Distinguish native timing from inferred timing. Do not extend final syllables across silence.

Suggested interface: provider search(track metadata) -> candidates; fetch(candidate) -> raw lyrics; independent parser -> canonical representation; recording validation -> quality ranking -> permitted persistent storage -> versioned TTML response. Support providers that combine search/fetch without redundant requests.

## Implementation order (recommendation, not completed work)

1. Verify LRCLIB richer timing fields; evaluate lrc.red, Unison and AMLL documented access. Add truthful identification and attribution.
2. Compare LyricsPlus, LiriQo and Better Lyrics with same metadata, candidate-level evidence and upstream deduplication.
3. Research authorized native provider access and parser fixtures; keep unofficial adapters out of production until reviewed.
4. Connect real backend to existing native renderer and durable worker; preserve old response path, manual corrections and failure recovery.
5. Benchmark 100 recordings: 25 popular Western, 15 older Western, 15 obscure/independent, 15 Japanese, 10 Chinese, 10 Korean, 10 alternate/live. Measure coverage, unique gains, native granularity, audible alignment, version accuracy, latency, and failure type. First validate the smaller existing eight-track set.

## Verification checklist

For every adapter record exact commit, source path, method/route, authentication, terms, attribution, upstream, request limits, response fields, fixture evidence, live test date and known failures. Record statuses separately: documentation only, source inspected, fixture tested, live tested, rights cleared. Never equate public code with permission to store/display lyrics. Keep credentials and raw copyrighted payloads out of reports.

## Related project files

- Musicat-Engineering-Notes.md
- Musicat-Lyrics-Research-and-Handoff.md

Read these for existing implementation decisions and prior local checkpoints. This new file supplements them rather than replacing them.
