# Musicat: audio playback and streaming architecture

**Research date:** 2026-12-07  
**Status:** Proposed engineering handoff; no implementation or migration authorized.  
**Scope:** Desktop playback, authorized media delivery, audio quality, buffering, caching, transitions, resilience and scale.

## 1. Executive decision

Keep the media control plane separate from the data plane and the real-time playback pipeline. Prefer immutable, directly range-readable audio objects, a persistent compressed-byte cache, worker-thread decoding and a bounded PCM queue feeding a long-lived audio output. Evaluate a Rust engine (Symphonia + CPAL + a resampler) against libmpv and the existing Musicat engine. Rodio is a useful intermediate baseline, not an automatic choice for network playback. Do not replace a working engine until tests establish a material benefit.

Prioritize exact recording identity, reliable seeking, uninterrupted playback and fast perceived start over speculative infrastructure. Default to original-quality playback when supported; provide explicit bandwidth-saving renditions. Implement gapless before crossfade. Do not advertise bit-perfect playback merely because the source is FLAC.

### Evidence conventions

- **S:** inspected upstream source excerpt; conclusions limited to the excerpt.
- **D:** upstream documentation or repository description; not independently demonstrated by execution.
- **P:** proposed Musicat design or analytical estimate, not observed behavior.
- **U:** unverified/open question requiring further inspection or testing.

Source links below are mutable branch snapshots or docs.rs source pages, not immutable commit references. No upstream code was built, no local audio loopback was measured, and no Musicat repository state was verified. This is a targeted source-level investigation, not a complete audit of every upstream subsystem. Before implementation, record release versions, commit SHAs and dependency feature flags, and reproduce the important behaviors.

## 2. Current Musicat constraints

The supplied `Musicat-Engineering-Notes.md` (Dec 6, lines 7–28) reports that Desktop is the intended listener application, Supabase handles identity and database authorization, and R2 holds original files and streaming copies. The upload resolver preserves selected upload IDs and already supports preload, cached audio and signed-link recovery. These are reported capabilities, not verified repository findings. The legacy Tauri app remains a fallback. A SoundCloud failure may trigger a YouTube substitute; this is incompatible with strict recording identity unless the listener explicitly chooses the substitute.

The supplied lyrics handoff (lines 14–21, 33–38) shows why exact recording timing matters: edits and alternate versions may have different syllable timings. Playback time must represent the selected recording's actual audible content, not request time or download progress. A recording change must invalidate timed lyrics unless a verified timeline mapping exists.

Non-goals: changing branding, acquisition providers, implementing a downloader, rebuilding the database, launching a CDN, or implementing Listen Together in this milestone. Only media the service has permission to stream, transcode and cache is in scope.

## 3. Upstream source investigation

### 3.1 Polaris — lean delivery (Rust)

**S:** [`src/server/axum/api.rs`](https://github.com/agersant/polaris/blob/master/src/server/axum/api.rs) imports typed HTTP ranges and the `axum_range` known-size/ranged response helpers. The inspected API excerpt also shows authentication extractors on collection routes. This establishes a range-aware HTTP API architecture, but does not by itself establish every audio endpoint's authorization, range validation or cancellation behavior. **D:** [repository](https://github.com/agersant/polaris) describes a personal collection streaming server and lists MIT licensing.

**P:** Borrow the narrow streaming surface: authorize a media identity, resolve a concrete file, hand delivery to a mature range implementation. Do not assume a personal-library server is a ready-made multi-tenant CDN. **U:** inspect the current full audio handler, path canonicalization, symlink behavior, MIME selection, and malformed range tests before borrowing any code. The available Polaris source snapshot was older than other inspected snapshots.

### 3.2 Navidrome — capability-aware delivery (Go)

**S:** [`core/stream/decider.go`](https://raw.githubusercontent.com/navidrome/navidrome/master/core/stream/decider.go), `MakeDecision`: derives source details from probe results where available, considers bitrate limits and direct-play compatibility before trying transcode profiles in preference order. The decision records media identity and source update time. This is a useful distinction between format capability and user quality preference.

**S:** [`core/stream/media_streamer.go`](https://raw.githubusercontent.com/navidrome/navidrome/master/core/stream/media_streamer.go), `NewStream`, `streamJob.Key`, `Stream.Serve`: original files have a seekable reader; transcoded output comes from a cache whose key includes media revision, output characteristics and offset. Seekable results use Go's HTTP content serving; non-seekable output explicitly advertises no ranges. Failure after bytes have been sent aborts the response. There are global and per-user transcode concurrency limits wired into construction. Optional estimated-length compatibility behavior is not appropriate for an exact-byte lossless pipeline.

**D:** [Subsonic API](https://navidrome.org/docs/developers/subsonic-api/) documents capability decisions, offset-based seeking for transcodes and decision refresh. [Configuration](https://navidrome.org/docs/usage/configuration/options/) describes the choice between continuing transcode work for cache reuse and cancelling on disconnect.

**P:** Use a deterministic rendition decision and cache key, including encoder version and input hash. Precompute frequently used output rather than pay repeated synchronous encode cost. Distinguish finished, seekable renditions from growing outputs. No arbitrary-length padding, fake range support, or per-user FFmpeg process on the normal lossless path. **U:** upstream file-cache internals and exact cancellation races not fully audited.

### 3.3 Jellyfin — direct play and encoding orchestration (C#)

**S:** [`Jellyfin.Api/Helpers/AudioHelper.cs`](https://github.com/jellyfin/jellyfin/blob/master/Jellyfin.Api/Helpers/AudioHelper.cs), `GetAudioStream`: constructs streaming state and branches among static live/remote/local delivery and a progressive FFmpeg result. Local static delivery delegates to a file-response helper; remote static delivery delegates to an HTTP helper. The encoding path supplies a job type and cancellation source. This is a reusable control-flow pattern, not proof of every underlying authorization or range behavior.

**P:** Keep Musicat's original and compatibility rendition decisions in one policy module shared by desktop and future clients. Avoid adopting video-oriented job/segment complexity unless compatibility or adaptive streaming requires it. **U:** inspect `FileStreamResponseHelpers`, encoding worker lifecycle and permissions tests before reproducing details. Jellyfin server is not a sample-accurate client mixer.

### 3.4 Symphonia — native decoding primitives (Rust)

**S:** [`MediaSourceStream` implementation](https://docs.rs/symphonia-core/latest/src/symphonia_core/io/media_source_stream.rs.html): a ring supports read-ahead and short backward reads; sequential refill grows from 1 KiB to 32 KiB. Large reads can bypass repeated buffer copies. Ordinary seek invalidates buffered data; `ensure_seekback_buffer` grows storage subject to power-of-two sizing. Refill calls the underlying synchronous source; it is not a network scheduler or persistent cache.

**D:** [Getting started](https://github.com/pdeljanov/Symphonia/blob/main/GETTING_STARTED.md) documents media-source wrapping, format probing and nonseekable input. **P:** implement a seekable reader backed by the transport/cache worker and call it only on decoding workers. Do not issue an HTTP operation for every small decoder read. Maintain separate format reader and decoder state per active/prepared deck. Handle decoder reset, discontinuity, packet timestamp and trim metadata explicitly.

**U:** validate each chosen crate version and codec feature (FLAC, ALAC, WAV, MP3, AAC, Vorbis, Opus as applicable); Opus and exotic formats must not be promised from the crate name alone. Audit `FormatReader::seek`, `FormatOptions`, packet trimming, codec reset and individual codec paths using fixtures. A successful seek may land before the requested sample: decode forward and discard to target. Validate against reference decoders.

### 3.5 Rodio — convenient high-level playback (Rust)

**S:** [`src/player.rs`](https://github.com/RustAudio/rodio/blob/master/src/player.rs), `Player::try_seek`, `clear`, `skip_one`, `get_pos`: uses shared control state, a seek request and feedback channel, atomic pause/stop state and a queue of sources. `try_seek` may wait for feedback. Its position interface accounts for speed/delay, but is not evidence of physical DAC presentation time. In the observed source, a superseded seek can close its feedback channel and return success.

**P:** Rodio is attractive for rapid local playback prototyping. Wrap control calls off the UI thread; use prepared, nonblocking PCM sources rather than assuming a network-backed lazy iterator is safe. A sample-accurate dual-deck engine with strict buffer ownership, explicit seek acknowledgement and underrun telemetry may be easier at the CPAL boundary. **U:** inspect pinned queue/mixer/decoder/output source and test source transition silence, format conversion, callback blocking and seek correctness. API names vary by version (older releases use Sink).

### 3.6 MPD — queue scheduling and crossfade (C++)

**S:** [`src/player/Thread.cxx`](https://github.com/MusicPlayerDaemon/MPD/blob/master/src/player/Thread.cxx), crossfade decision block: waits until the next decoder is ready and its pipe contains data, waits for MixRamp analysis where applicable, then calculates required overlap chunks using gain information, audio format and remaining buffer capacity. This demonstrates readiness-gated transitions rather than starting a fade on a wall-clock timer.

**D:** [MPD user manual](https://github.com/MusicPlayerDaemon/MPD/blob/master/doc/user.rst) describes track/album ReplayGain, software versus hardware volume and format requirements for crossfade, plus optional MixRamp analysis. [Protocol](https://github.com/MusicPlayerDaemon/MPD/blob/master/doc/protocol.rst) separates queue controls and crossfade settings.

**P:** Borrow the scheduling pattern, not necessarily GPL implementation code. Keep a current and next prepared deck, bounded PCM queues and explicit transition admission. Start with predictable equal-power fade; experiment with loudness-aware overlap only after basic transitions pass. MPD as a separate daemon is a valid baseline, but introduces another process and its own queue/state protocol. **U:** curl input/reconnect internals, output plugins and crossfade mixing math need a deeper pinned-source audit.

### 3.7 mpv — mature media pipeline (C/libmpv)

**S:** [`player/audio.c`](https://github.com/mpv-player/mpv/blob/master/player/audio.c): output initialization preserves the existing audio device under strong gapless mode, or under weak gapless if the format is compatible; otherwise it reinitializes. When the previous audio output is still playing, synchronization can advance without waiting for another full-queue notification. The reload path resets output and filter state. [`demux/demux.c`](https://github.com/mpv-player/mpv/blob/master/demux/demux.c) exposes independent forward/backward byte budgets, cache time and hysteresis controls. This demonstrates independent output lifecycle and packet buffering.

**D:** [mpv manual](https://github.com/mpv-player/mpv/blob/master/DOCS/man/mpv.rst) discusses latency tradeoffs. [mpv official manual](https://mpv.io/manual/master/) is the reference for cache, gapless, replaygain, audio-device and client API options; exact pinned-version options need confirmation. Keeping an output device alive does not alone guarantee remote gapless transitions if the next source is not ready.

**P:** libmpv is the strongest integration challenger because it can avoid building most demux/decode/device machinery. Test with real signed URLs and range transport, plus explicit next-track preparation. Prefer an engine adapter rather than exposing mpv properties directly to application state. **U:** verify playlist prefetch behavior, independent custom I/O integration, crossfade (do not assume native crossfade exists), accurate presentation position and licensing/build feature constraints.

### 3.8 CPAL and FFmpeg — supporting candidates

**D:** [CPAL API](https://docs.rs/cpal/latest/cpal/) documents device callbacks, output buffers and dedicated delivery threads. **P:** CPAL is a low-level output candidate, with application-owned scheduling and DSP. Never block its callback on network, disk or UI. Test WASAPI, CoreAudio and Linux output routes separately. FFmpeg/libav is a broad codec and resampling candidate and an offline rendition/reference-tool candidate; this research did not audit its internal demux/reconnection code. Consult [FFmpeg legal](https://ffmpeg.org/legal.html) and [protocols](https://ffmpeg.org/ffmpeg-protocols.html) before integration. Rubato or libsoxr are resampler candidates, not evaluated winners. GStreamer and platform-native audio APIs are additional challengers requiring a separate spike.

## 4. Objective alternatives

Qualitative assessment, not benchmark results.

| Candidate | Benefits | Costs and risks | Disposition |
|---|---|---|---|
| Existing Musicat engine | Lowest migration risk; reported preload/cache/refresh already exist | Internals and precision unverified | Measure first; retain fallback |
| HTMLMediaElement / Web Audio | Fast integration, OS/browser decoding, mature network handling | Webview differences, limited cache and output timing control, gapless/crossfade complexity; whole-file decode is memory-heavy | Baseline, reasonable if targets pass |
| Rodio | Ergonomic Rust controls and sources | Need to prove callback safety and timeline semantics; custom networking and dual decks | Prototype baseline |
| Symphonia + CPAL + resampler | High control, explicit PCM timing, modular cache and DSP | Highest implementation and test ownership, codec coverage gaps, device edge cases | Leading custom-engine candidate |
| libmpv | Mature formats, playback state, device handling, packet cache | Native packaging, build licenses, cache integration and custom transition limitations | Primary challenger |
| FFmpeg + custom output | Codec coverage and powerful resampling | FFI, process/library footprint, lifecycle and licensing complexity; still need scheduler | Compatibility fallback or offline encoding |
| MPD daemon | Proven queue/decoder scheduling, crossfade, ReplayGain | Separate daemon lifecycle, protocol adaptation, UI state duplication | Reference and benchmark |
| GStreamer | Composable graphs, mature media pipeline | Plugin deployment, platform consistency, learning curve | Revisit if custom/MPV fail |

Decision weights (proposed): correctness/reliability 30%, quality/transition behavior 20%, latency 15%, maintainability 15%, platform/package/licensing 15%, resource use 5%. Score only from reproducible tests. Any recording substitution, stale-generation output, permission leak or persistent callback underrun is a disqualifying correctness failure regardless of score.

## 5. Proposed architecture

```
UI / media keys / lyrics / session commands
               |
       Playback controller (single writer, versioned snapshots)
               |
       authorized media resolver ---- catalog/auth API
               |                             |
       transport scheduler  <--------- immutable object store/CDN
               |
       compressed-byte cache (RAM + disk)
               |
       demux/decode workers: current deck | prepared deck
               |
       trim -> resample -> channel map -> gain -> transition mixer
               |
       bounded PCM ring -> device callback -> audio system/DAC
               |
       presentation clock -> events, lyrics, listening stats
```

The diagram is logical; engine adapter may delegate several stages to a mature library. UI holds no authoritative decoder or audio-output state. Native engine owns player state; API owns permissions, asset selection and immutable metadata. CDN/object store delivers bytes without involving the application server for every chunk. Separate credential refresh from the audio callback. Keep API contracts storage-vendor neutral.

### 5.1 Identity and media descriptor

Proposed fields: recording_id, upload_id (where applicable), asset_id, asset_revision, rendition_id, byte_length, content_hash, strong validator, codec, container, sample_rate_hz, bit_depth, channel_layout, duration_frames, encoder_delay/padding or equivalent trim evidence, capability flags, gain metadata and its provenance. Transport handle contains temporary URL, expires_at and range capability; never treat URL as identity. Record exact asset and recording on every playback attempt. A new URL for the same revision may resume. A changed revision must restart or explicitly re-resolve rather than splice bytes. Different recordings cannot be silently substituted even if title and artist match.

Define separate source, rendition and presentation-quality indicators: original FLAC can still undergo resampling, mixing or normalization. Lossless derived FLAC is not necessarily the original recording asset if downsampled. Mark provider-only/nonseekable streams as limited and disable unavailable operations rather than fabricating seekability.

### 5.2 Control state and concurrency

States: idle, resolving, buffering, playing, paused, seeking, rebuffering, ended, failed. Prepared-next deck state is independent. Commands: load, play, pause, seek, skip, queue revision, device selection, volume, quality policy, stop. Each load/seek carries a monotonic generation and command ID; workers check before publishing data, after I/O and before committing queued PCM. Only one control actor can transition state. UI receives acknowledged state, pending target and error separately. Cancel old generations, discard stale samples and never block the UI waiting for native worker termination. Distinguish user pause from buffering pause and device failure.

Output callbacks consume a preallocated single-producer/single-consumer ring. No allocation, blocking locks, disk, networking, log formatting or IPC. Producer owns decoding, resampling and mixing. Callback writes silence on underrun, increments atomic counters and does not count silence as recording progress. Use an explicit discontinuity marker or safe generation-swapped ring; avoid producer overwriting unread samples or resetting ring indexes concurrently. Device changes happen on a control worker. Separate EOS from temporary lack of bytes.

## 6. HTTP transport and media delivery

**D:** [RFC 9110, ranges and conditional requests](https://www.rfc-editor.org/rfc/rfc9110.html#name-range-requests) defines partial responses, validators and unsatisfiable ranges. [R2 presigned URLs](https://developers.cloudflare.com/r2/api/s3/presigned-urls/) are temporary bearer capabilities. [Cloudflare range behavior](https://developers.cloudflare.com/cache/reference/range-requests/) describes cached range handling; it does not establish that an R2 presigned endpoint automatically uses a custom-domain CDN.

**P:** Normal route: authorize recording/rendition; return a short-lived GET capability plus immutable descriptor; direct HTTP fetch; reuse connections and coalesce adjacent intervals. For R2, verify actual endpoint, CORS (if web), range behavior, CDN route and billing separately. Use a cache-aware authenticated edge only when justified by revocation requirements or delivery performance. Authenticate before shared cache lookup; never expose private objects through a public cache key. Avoid a central API proxy for bulk bytes unless required by security or provider restrictions.

### 6.1 Range contract

Request contiguous intervals using `Range: bytes=start-end` and identity content encoding. When using a strong validator with `If-Range`, confirm origin support and signature compatibility; otherwise enforce immutable revision and validate response identity. For 206, validate Content-Range start/end/total, bytes received and validator. Do not trust Content-Length alone. 200 in response to Range may mean ignored Range or validator mismatch: never append to a nonzero offset; revalidate and switch to bounded whole-object sequential handling or fail seek. 416: validate length and distinguish legitimate EOF from stale object metadata. No sparse holes treated as zero audio. Reject unexpected multipart, redirects to unsafe destinations and compression that changes byte coordinates. Limit response lengths and untrusted headers. HEAD is optional; prefer catalog size or a small GET if HEAD requires its own signed operation.

Use 256 KiB initial chunks as an experiment, grow to 512 KiB–2 MiB for sequential reads, coalesce contiguous needs, and prioritize seek-critical reads. These are not upstream defaults. A continuous streaming GET may be cheaper/faster for sequential playback; evaluate it against range blocks. Do not wait for a whole large chunk to finish before exposing contiguous received data to the decoder. Limit per-client concurrency (initially current stream plus one next-track prefetch; permit one urgent seek request). Abort obsolete requests. For storage persistence, use checksum-verified complete chunks and never mark an incomplete interval durable.

### 6.2 Rendition policy

Prefer direct original FLAC/ALAC/WAV or supported lossy original. Precompute a compatibility FLAC only when needed, and an optional Opus/AAC/MP3 bandwidth-saving variant with explicit user policy and actual codec availability. Do not transcode lossy input into FLAC and call it improved lossless. Validate output duration, trim and source linkage. Worker idempotency key: input hash + rendition profile + encoder version; stage, probe, verify then atomically publish. Limit CPU/time/memory; sandbox untrusted media. Growing output should not masquerade as a finished seekable file. For large deployments, run encoder workers independently of API requests. Use HLS/DASH only if future clients need adaptive bitrate, segmented CDN delivery or another demonstrated benefit; segment boundaries, encoder delay and timeline mapping add complexity for music. Avoid HLS for the initial exact lossless path.

## 7. Buffering, preloading and caching

Three different layers serve different purposes: transport bytes tolerate variable network performance; decoder-side packet buffering handles codec/demux needs; PCM buffering absorbs scheduling jitter and supplies deterministic audio. Do not build multiple huge buffers that all contain the same bytes.

Initial proposed tuning (measure, not promises):

| Parameter | Initial value / policy |
|---|---|
| Startup audio | 150–300 ms decoded PCM plus 2–4 s contiguous compressed coverage on healthy connection; allow faster warm start |
| PCM low/high watermark | 100 ms / 750 ms per active deck, bounded by 2 s except explicit fade requirements |
| Network read-ahead | 10–30 s of current audio; grow to 60 s on unstable network subject to byte cap |
| RAM compressed bytes | 16–64 MiB total, shared cap; evict inactive intervals first |
| Disk streaming cache | 2 GiB default, user configurable, low-free-space floor |
| Next-track preparation | Begin when current buffer is healthy and predicted boundary is within 15–30 s; earlier on slow connection |
| Next-track ready | Header/probe complete, trim known, at least startup PCM ready; fade requires enough overlapping PCM |

Estimate encoded consumption from measured contiguous coverage and bitrate, not file-average bitrate alone. Track actual sustained goodput and RTT; adaptive target increases when stalls recur and shrinks on stable links. A useful heuristic for time to replenish a buffer is bytes needed / conservative goodput + RTT. If current reserve falls below projected replenishment time plus margin, cancel/defer prefetch. Separate startup gate from steady-state high watermark. Rebuffer resume threshold should exceed startup threshold (e.g. 1–2 s PCM/contiguous readiness) to prevent oscillation; measure effect on time-to-resume. For offline cache hits avoid unnecessary remote resolution if a valid offline entitlement exists.

### 7.1 Memory sizing

Decoded PCM bytes = sample_rate × channels × bytes_per_sample × seconds. Stereo f32 at 48 kHz uses 384,000 B/s; 2 s is 0.768 MB per deck. At 192 kHz it uses 1.536 MB/s; 2 s per deck is 3.072 MB. A 10 s stereo 192 kHz fade could require 15.36 MB per deck if fully buffered. Do not decode entire tracks: four minutes of stereo f32 192 kHz is 368.64 MB. Crossfade should mix incrementally and bound overlap reserves. Track memory against process RSS including decoder internals and UI, not just ring size.

### 7.2 Persistent cache design

Key by authorization namespace plus asset revision/rendition/content hash and chunk interval. Maintain manifest/index (SQLite candidate) with covered intervals, byte counts, state, last use, expiry/entitlement, checksum and pinned/active references. Use temporary files, fsync where durability requires it, atomic rename and manifest commit; recover orphans on startup. Coalesce same-key fetches with a single in-flight owner; readers may consume validated contiguous bytes as available. A cancelled consumer must not cancel shared work needed by another. Evict by size-aware LRU initially, protect active/next/pinned data, enforce per-account limits and free-space floor. Stream without persistence if disk is full, retaining bounded RAM. Reject malformed or incomplete cached data; repair by range fetch. Never key by title, filename or signed URL.

Cache is not authorization. Sign-out/account switch clears or cryptographically isolates private cache and cancels old playback. Define offline permission policy separately: online revocation can stop playback promptly when checked; offline revocation cannot be instantaneous. If offline playback is allowed, use bounded signed entitlements, device/account scope, expiry and user-visible limitations. Encrypt private cache with OS-keystore-protected keys if required; do not promise DRM or prevention of copying. Never persist signed URLs or credentials in cache manifests or logs.

## 8. Seeking and timing

Translate UI time into source sample/frame timeline (integer rational units). Use container seek tables/index and demux seek; do not infer a byte offset from fraction of duration for variable-rate codecs. For FLAC, seek tables may be absent; test demuxer fallback and optional ingest seek indexing. For MP4/M4A, tail metadata may require noncontiguous reads; consider a verified fast-start remux where permitted. MP3 VBR headers may be inaccurate/missing; use appropriate scan/index strategies. For Opus/AAC/MP3 honor pre-skip, priming, padding and decoder preroll as exposed by container/decoder. Exact-seek algorithm: increment generation, stop stale production, flush stale output as supported, seek to valid earlier packet, reset decoder and resampler state, decode/discard to requested presentation sample, refill and acknowledge actual position. Clamp end-of-track, distinguish no index from nonseekable stream, and debounce scrub events while committing the final user target. Do not report success for a superseded seek. Test output hardware queue flush separately because already submitted samples can be audible.

Clock: anchor recording frame to monotonic time and rendered device frame counters; subtract estimated output latency where supported. Distinguish submitted PCM from presentation. During underrun, freeze recording progress rather than advancing through synthetic silence. Emit clock snapshots with generation, recording ID, position, rate, timestamp and latency uncertainty. UI extrapolates only while playing, resynchronizes on events and stops on pause/stall. Lyrics use this clock, not JavaScript timers as the source of truth. Listening statistics count actual audible playback spans, not downloads, prefetches or repeated seeks. Track seek/discontinuity events separately.

## 9. Gapless playback and crossfade

Gapless means the final valid sample of A is immediately followed by first valid sample of B, after removal of documented codec padding, with no injected silence or duplicate audio. A file's intentional silence is music content and must remain. Prepare B before A ends: authorize, probe, fetch, initialize independent decoder, apply trim, prime resampler, fill buffer. Commit boundary at exact mixed-output frame; output device stays open. Reuse output format when compatible. For differing source formats choose a stable shared device format with high-quality resampling, or in a separate exclusive/native-rate mode reopen the device and disclose a possible gap. Test resampler filter delay/tail at boundaries; do not add padding twice if decoder already trims. Adjacent same-album tracks should default to gapless, not fade.

Crossfade is optional and distinct: overlap two decoded streams on the same output frame grid. Proposed equal-power gains for normalized overlap progress x in [0,1]: gA=cos(pi*x/2), gB=sin(pi*x/2). Identical correlated signals can peak above full scale, so reserve headroom and optionally limit only when DSP enabled. A fade of 0 is gapless. Clamp overlap to available actual content and configured duration; do not begin until B is ready. If B is unavailable, continue A and use gapless if readiness catches up; otherwise buffer between tracks rather than cut A early. If B fails mid-fade, ramp back to A if content remains, else enter explicit buffering. A seek/skip cancels the transition and establishes a new generation. Maintain separate deck times and a defined UI handoff (proposed when incoming gain exceeds outgoing gain); stats store both audible contributions and no double counting of elapsed session time. Disable crossfade in strict bit-perfect and synchronized session mode initially. MixRamp/loudness-aware cue selection is later work, not necessary to get gapless right.

## 10. Quality, DSP and ReplayGain

Distinguish source lossless, decoded PCM fidelity and device bit-perfect output. Lossless file integrity can be checked via asset hash and decoded reference comparison. In shared audio mode the operating system may resample, apply effects or change format. Do not claim bit-perfect unless output format, channel layout, gain, DSP, exclusive mode and loopback/device evidence support it. Native integer sample preservation is required for strict paths; f32 can exactly represent ordinary 24-bit integer samples when scaled appropriately but cannot preserve every possible 32-bit integer value. Select output API and conversion rules accordingly. Bluetooth is usually a separate codec path; disclose device limitations. No upsampling marketed as higher source resolution.

Proposed modes:
- Original quality: choose best compatible source rendition; ordinary system mixing permitted, show actual source/output format where known.
- Data saver: user-selected lower bitrate; explicit quality change, no silent fallback to another recording.
- Exclusive/bit-perfect experimental: native integer path, no ReplayGain, fade, EQ, limiter, digital volume or resampling; fail clearly or request opt-in fallback if unavailable.

ReplayGain: ingest track gain, album gain, track/album peak and provenance; preserve tag convention (ReplayGain and R128/Opus gain are not interchangeable without conversion). If user enables track or album normalization, convert dB to linear multiplier `10^(dB/20)`, include preamp, apply clipping prevention from valid peak metadata or bounded limiter policy. Album gain only when album context and metadata are reliable; otherwise track gain. Unknown gain remains unity or a separately documented fallback. Analyze owned/authorized audio asynchronously if tags missing using a validated loudness tool; do not analyze whole tracks at first play. Avoid double-applying codec output gain. Gain before crossfade; volume control after mixing; maintain smooth short ramps for changes to avoid clicks. Use high-quality bandlimited resampling and test passband, aliasing, impulse/tail delay and CPU. Dither only when reducing integer precision where appropriate, not repeatedly across stages. Keep DSP settings visible and persist per user/device.

## 11. Recovery and fault handling

| Fault | Required behavior |
|---|---|
| Timeout, reset, truncated range | Preserve validated contiguous bytes; retry missing suffix of same asset; capped exponential backoff with jitter and playback deadline |
| 401/403 on expired URL | Single-flight authorized refresh; same revision only; distinguish permission denial from expiry; no retry storm |
| 404/410 | Re-resolve metadata once; report asset unavailable or revision changed; never silently substitute |
| 429/503 | Respect Retry-After if present; defer prefetch, prioritize active playback, circuit breaker on repeated failures |
| 416 / validator mismatch | Revalidate descriptor and length; discard incompatible cache intervals; restart with new revision if authorized |
| Network offline | Continue available decoded/encoded reserve and authorized cached content; enter rebuffering when exhausted; reconnect automatically with bounded retry |
| Corrupt cache or packet | Invalidate affected chunk; retry once; distinguish recoverable decode error from integrity failure; never loop indefinitely |
| Audio device loss/sleep | Freeze presentation clock, reopen output off callback, rebuild format and resume at acknowledged content position; explicit failure if unavailable |
| Disk full | Disable writes, evict safe unpinned chunks, continue with bounded RAM |
| User skip/seek/stop | Invalidate generation, cancel obsolete jobs, never publish late results |
| Revoked permission | Stop refresh and protected playback per policy, invalidate entitlement and private cache; not a generic network retry |

Proposed retry delays 250 ms, 500 ms, 1 s, 2 s, capped near 5 s with jitter, adjusted to current reserve and server advice. After a bounded interactive recovery window (e.g. 30 s), show retry action; network-online events can trigger a new attempt. Avoid replaying already audible content on reconnect. If compressed reader can resume seamlessly, retain decoder state; if not, reconstruct at last presentation sample and discard preroll. Refresh before expiry for active streams only as needed; skew and TTL are configurable. Backoff is transport policy, never audio-thread sleep. Report specific causes instead of a generic player error.

## 12. Scale and operating economics

Object storage + direct delivery scales independently of auth API and encoder pool. For N concurrent listeners with average encoded bitrate b Mbps, steady payload throughput ≈ N*b Mbps, ignoring protocol overhead, prefetch waste and cache hits. Example: 1,000 listeners at 1 Mbps = 1 Gbps; 10,000 = 10 Gbps. One listening hour at 1 Mbps = 450 MB decimal; 1,000 listener-hours = 450 GB. At 0.256 Mbps, one hour ≈115.2 MB; at 4 Mbps, 1.8 GB. At 100,000 tracks averaging 30 MB, originals consume 3 TB; at one million, 30 TB before replicas and renditions. Optional 8 MB rendition adds 0.8/8 TB respectively. Actual catalogs and compression ratios vary.

A 512 KiB range at 1 Mbps represents about 4.19 s average audio; one listening hour uses roughly 859 GETs if every block needs a separate request. A 2 MiB block is about 215 GETs/hour, but may waste more data on skips. Measure sequential GET vs adaptive range batching and retry behavior. Estimate costs as storage GB-month × unit price + request counts × unit price + paid egress × bytes + encoding CPU + auth/observability. Do not assume a zero-egress vendor implies zero streaming cost, or that a CDN caches signed URLs efficiently by default. Current tariffs were not independently priced in this handoff.

Precompute rendition only for explicit compatibility policy and measured demand; popular items benefit most. Coalesce duplicate jobs, queue with backpressure, cap per-user and global transcodes. Protect against range amplification and abusive prefetch. Track origin bytes/listener-hour, requests/listener-hour, cache hit by bytes, prefetch waste, codec distribution and transcode CPU seconds. Scale workers and delivery separately from catalog database. A single-user media server's design is not proof of platform capacity.

## 13. Security, privacy and licensing

Authorize every playback descriptor request against current ownership/sharing policy. Signed GET URLs are bearer secrets; use short TTL, HTTPS, path-scoped operation, no public bucket, no logs/analytics containing query string. Avoid shared edge caching of private assets unless authentication happens before lookup and cache isolation is deliberate. Never accept arbitrary remote URLs without SSRF protections; provider adapters must enforce allowed destinations, redirect limits and address filtering. Sandbox decoding/transcoding malformed media with limits on sizes, metadata, channels, rates, duration and CPU. Maintain dependency updates and fuzz corpus. No secrets in UI logs, crash reports or disk manifests.

Preliminary licensing screen (not legal clearance): Polaris MIT; Rodio and CPAL generally permissive MIT/Apache-2.0; Symphonia MPL-2.0 file-level copyleft; Navidrome and Jellyfin GPL-family; MPD GPL-family; mpv default GPL with possible LGPL-only build subject to configure options and dependencies; FFmpeg LGPL/GPL/nonfree combinations vary by build. Verify exact release license files, per-file headers, optional codec libraries, notices, source-offer obligations and platform distribution terms. See [Polaris](https://github.com/agersant/polaris), [Rodio](https://github.com/RustAudio/rodio), [CPAL](https://github.com/RustAudio/cpal), [Symphonia](https://github.com/pdeljanov/Symphonia), [Navidrome](https://github.com/navidrome/navidrome), [Jellyfin](https://github.com/jellyfin/jellyfin), [MPD](https://github.com/MusicPlayerDaemon/MPD), [mpv](https://github.com/mpv-player/mpv), [FFmpeg legal](https://ffmpeg.org/legal.html). License screen is provisional, not a pinned bill of materials. Do not copy GPL routines into a differently licensed application without review; independent reimplementation of architectural ideas is preferred. Running a separate process is not automatically sufficient to settle every distribution question. Codec patent/licensing and rights to music, artwork and lyrics are distinct from code licenses. Review before shipping commercial distribution.

## 14. Observability and benchmark gates

Targets below are hypotheses, not claims of current performance. Compare same build, hardware, codec and network profiles; report p50/p95/p99 and sample counts, separate cold process/cache from warm cache. For TTFA, measure from accepted play command to first non-silent fixture sample at loopback, not just decoder-ready event. Capture device latency and output format.

| Metric | Initial acceptance target |
|---|---|
| Warm local play p95 | <150 ms to audible fixture |
| Cold remote play p95 | <1 s under 50 ms RTT, 25 Mbps, no loss, typical 16/44.1 FLAC |
| Cached seek p95 | <250 ms, exact decoded target within one sample on supported fixtures |
| Remote seek p95 | <750 ms under same healthy profile with usable index |
| Gapless same-format | zero inserted/dropped PCM frames in deterministic test, no audible gap in loopback |
| Crossfade | expected sample envelope within numeric tolerance; no unplanned clipping |
| Rebuffer ratio healthy network | <0.1% of active listening time; report absolute stall count |
| Network interruption | no audible stall if available reserve covers outage and refill; otherwise recover without duplicate/wrong audio |
| Playback callback | no blocking I/O/allocations; zero underruns in 2 h healthy local playback |
| Resource use | bounded cache/RAM over 8 h, no monotonic handle/thread growth; measure CPU by format |
| Exact recording / privacy | zero wrong assets, stale seek audio after flush, unauthorized cached reads or signed URL leakage |

Instrument resolver latency, DNS/connect/TLS, time to first byte, decoder initialization, first PCM, first submitted and estimated presented sample, seek completion, buffer watermarks, underrun count/duration, retry reason, output reopen, disk bytes and cache hit, prefetch waste, transition missed deadline, queue generation. Use trace IDs with sanitized asset identifiers, no raw URLs or private metadata; aggregate with bounded cardinality. Separate hardware/system delay from engine delay. Use histograms and sampled traces rather than callback logs.

### Test corpus and method

Use generated or authorized fixture media: known impulse/ramp/sine/silence sequences, continuous signal split into album tracks, 16/44.1 and 24/96 FLAC, 24/192 FLAC, ALAC in MP4, VBR MP3 with/without gapless headers, AAC priming, Opus pre-skip if supported, mono/stereo, unusual channels, corrupted/truncated files, absent seek tables, long tracks, cover-heavy metadata and MP4 tail metadata. Compare decoder output with trusted reference and source PCM where applicable. Test source-format transitions, intentional silence, crossfade clipping, ReplayGain peak and album consistency, source/output fidelity. Do not assume a browser or one OS gives the same timing as another.

Network matrix: LAN; 50/150/300 ms RTT; 0/1/3% packet loss; throughput 0.5x/1.2x/5x encoded bitrate; burst jitter; disconnect for 1/5/20 s; expired link mid-range; changed ETag; ignored Range; wrong Content-Range; 416; redirects; partial body; 429; API unavailable while media remains reachable. Use a controlled local fault proxy or network emulator, not production outages. Test cancellation during every I/O phase, rapid scrub, skip storms, queue reorder, sign-out mid-stream, revocation, low disk, crash/restart and concurrent cache consumers.

Platform matrix: Windows WASAPI shared/exclusive, macOS CoreAudio, Linux where supported, Bluetooth, wired DAC, sample-rate changes, unplug/replug, sleep/wake, media keys, multiple devices and system mixer. Capture PCM at engine and OS loopback separately; loopback is not proof of DAC bit-perfect behavior. Use randomized seek/queue operations with deterministic seed, fuzz malformed inputs, track memory during long soak. Run ≥100 startup/seek trials per main profile and enough long sessions to measure stalls; rare failures need larger samples. Archive machine, OS, engine commit, feature flags, network config, fixture hashes and raw measurements.

## 15. Integration and rollout handoff (future work only)

1. Inventory current native/Desktop and Tauri playback paths, source resolver, cache key semantics, media API, device clock, queue/lyrics events. Pin current code and run baseline; do not assume previous reports reflect current branch. Write an engine adapter contract with state/generation and descriptor semantics.
2. Benchmark existing engine, libmpv and custom Rust minimal pipeline against same fixtures. Include packaging/license verification and real R2 authorized range tests. If existing engine satisfies gates, improve incrementally rather than replace. If libmpv meets customization and distribution needs, prefer its mature components; choose custom engine only when measurable needs justify ownership.
3. Build transport/cache in isolation with deterministic HTTP fixture tests, account boundaries, cancellation, signed URL refresh and offline policy. Keep feature flags. Then connect one chosen engine using direct original-quality playback.
4. Validate seeking, clock and gapless first. Integrate lyrics and statistics; establish playback events from actual audio rather than UI. Then optional ReplayGain, crossfade, explicit data-saving renditions and device mode improvements.
5. Canary with owner/disposable tracks, compare metrics, then small friends cohort when release checks are met. Keep fallback engine adapter and compatible cache version; rollback by feature flag and purge only incompatible entries. No catalog destructive migration. Record benchmark artifacts and release blockers.
6. Extend Listen Together after exact identity and clock API are stable. Shared session commands carry recording/rendition identity and authoritative target timeline, not signed URLs. Each member independently authorizes playback. Buffer before coordinated start, permit bounded rate correction only in non-bit-perfect mode, disable crossfade initially, surface drift uncertainty, handle rejoin/seek with generation and session sequence. Detailed clock sync belongs in separate session research.

### Proposed decision records

- ADR-A01: immutable media identity and direct range delivery (approve after security/endpoint test).
- ADR-A02: engine selection deferred until comparative benchmark.
- ADR-A03: transport/cache ownership independent of UI and engine-specific state.
- ADR-A04: gapless default, crossfade optional, quality modes explicit.
- ADR-A05: permission-aware offline cache; product owner must choose entitlement and revocation policy.
- ADR-A06: original-first rendition policy, no automatic wrong-recording substitution.

## 16. Open questions and limitations

- Current Musicat repository implementation, platform targets and baseline timing were not inspected or benchmarked in this session. Current project notes are evidence of reported behavior only.
- Upstream sources were targeted excerpts, sometimes mutable or older cached snapshots. Polaris handler end-to-end, MPD network input, Rodio mixer/queue callback execution, Symphonia individual codec trim and seek, mpv custom I/O and prefetch, Jellyfin response helper internals, Navidrome file-cache internals and FFmpeg internals still need pinned-source follow-up. No upstream project is proven faster by this review.
- Decide distribution license and allowed dependencies; review exact library versions, optional features, codec rights and streaming entitlements. No full SBOM was produced.
- Decide supported OS/device scope, offline entitlement, quality-mode defaults, cache cap, session crossfade policy and actual service budget. Numeric defaults and gates are research proposals chosen without owner approval.
- Measure catalog codec mix, source durations and file sizes; real network conditions, signed URL TTL and origin range semantics; whether R2/CDN routing meets revocation and cache goals. No production API or storage configuration was changed.
- Evaluate whether direct playback meets target on low-bandwidth connections; decide rendition creation from measurements, not assumptions.

**Final recommendation:** approve a benchmark and contract-design milestone, not an implementation rewrite. The leading architecture is engine-agnostic authorized direct delivery plus a persistent compressed cache and sample-aware native playback. The custom Rust engine is a candidate, not a predetermined winner. The strongest near-term improvement may be strengthening the current engine if it meets the same correctness and quality gates.
