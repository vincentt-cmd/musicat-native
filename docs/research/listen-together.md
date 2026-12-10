# Listen Together: synchronized multi-user playback

**Musicat engineering research and handoff** · 2026-12-07  
**Status:** Research complete for the inspected scope; architecture proposed, not approved or implemented.  
**Destination:** `docs/research/listen-together.md`

## 1. Executive decision

Build Listen Together as a **server-authoritative shared media timeline, with independent, authorized playback of the same recording on each device**. Synchronize the time at which audio is presented, not the time at which a network message arrives. A host is a privileged controller, not the clock or the server. Each client resolves and buffers its own audio; room traffic carries commands, snapshots, queue changes and readiness, never music bytes or bearer URLs.

The best conceptual combination is Jellyfin's authoritative group state and scheduled commands, Snapcast's output-aware clock and drift discipline, and Syncplay's reconciliation of independently loaded media. Do not adopt any of the three as a complete embedded subsystem. Start with the existing private Supabase Realtime channel and a transactional room command API if they meet measured latency and revocation requirements; keep the wire contract transport-independent so a dedicated WebSocket room coordinator can replace them. Use a common clock authority from day one.

Critical findings:

- A private realtime channel is not itself an authoritative session or a durable command log. Broadcast authorization is cached, so removing a member in Postgres alone does not immediately end their receive access [R12–R15].
- Playback clock error, command delivery delay, decoder startup, output buffering, and physical device delay are different quantities. A low ping does not imply synchronized speakers.
- Matching track names or ISRCs is insufficient for exact audio alignment. Prefer the same immutable Musicat asset in the first release. Never silently substitute a different recording.
- A single slow or disconnected client must not indefinitely stop an otherwise healthy room. Use bounded readiness, an explicit late-join path, and membership leases.
- Aim for remote social listening first, not same-room phase coherence. Snapcast's reported sub-millisecond results concern a different architecture and are not Musicat measurements.

### Evidence labels

**Verified source:** inspected upstream source text or explicit primary documentation, with links below. **Reported:** Musicat project notes or upstream issue claims, not independently reproduced. **Proposal:** recommended Musicat design or starting parameter; not an existing implementation or measured result. **Open:** further inspection or testing required.

Upstream files were read through publicly served branch snapshots on the research date; no immutable commit hashes were established, no repositories were built or executed, and no latency measurements were performed. Line references are navigation aids and may shift. The two Musicat handoff notes dated December 6 provide the baseline; the actual current Desktop/native repository, database schema, deployment and existing Listen Together implementation were not audited. Confirm these before choosing migrations or changing behavior.

## 2. Product boundary and current baseline

**Reported:** Musicat engineering notes specify Supabase Auth/Postgres, private Realtime channels with existing session membership and role rules, R2 originals/streaming copies and authorized signed URLs. Its upload resolver preserves the selected upload ID, supports caching, preloading and signed-link recovery. A SoundCloud error can currently fall back to YouTube. Existing uploads should retain stable identifiers; cross-provider identity links should be evidence-backed. The lyrics handoff reports wrong-cut retrieval in four of eight LiriQo top results in its small evaluation; this is evidence that metadata similarity is not sufficient, not a playback benchmark.

**Proposal:** preserve current account and role semantics pending code review. Disable silent provider fallback inside shared playback, while leaving solo playback policy unchanged. A future external provider must prove playback entitlement, precise timeline correspondence, seek behavior, and programmatic control before entering synchronized rooms. Initially support authorized Musicat uploads only. No media relay from a host, no sharing credentials or signed URLs, no local-library scanning requirement, no changes to recommendation or lyrics systems in this milestone.

Define two different products:

| Property | Remote Listen Together (scope) | Multiroom / same acoustic space (future) |
|---|---|---|
| Goal | Friends hear the same musical moment | Speakers combine without audible echo/comb filtering |
| Media | Each client fetches its own approved asset | Often common timestamped PCM stream |
| Clock | WAN offset estimation; imperfect paths | LAN clock, device-latency calibration |
| Initial engineering target | Tens to low hundreds of ms, see §12 | Much tighter; separate hardware-dependent validation |
| Failure | Catch up one listener | Coordinated sample playout |

## 3. Source-code investigation

### 3.1 Syncplay — independent players, approximate shared position

**Verified source:** [R1–R4], Python/Twisted client and server. `protocols.py`'s `PingService.receiveMessage` estimates RTT from echoed timestamps, smooths it, and derives forward delay using the peer's RTT. State messages carry position, paused state, seek flag, setter and timing fields. In `client.py`, `updateGlobalState` advances a playing position by estimated message age before reconciliation. `_changePlayerStateAccordingToGlobalState` handles explicit seeks, pause changes and drift; `_slowDownToCoverTimeDifference` lowers player speed and restores it using separate entry/exit thresholds. Defaults in `constants.py` include a 1 s server state interval and 0.95 slowdown rate; rewind/fast-forward thresholds are measured in seconds.

`server.py`, `Room.getPosition` and `ControlledRoom.getPosition`, can derive room position from watchers/controllers rather than solely a server-generated timeline. `ControlledRoom.canControl` checks controller membership. Room code also stores playlist and current index and handles join/leave; the client factory supports reconnection. The project explicitly does not distribute the media [R1].

**Interpretation:** Syncplay's flexibility with independent media sources makes it relevant to Musicat, but second-scale correction and a slowest-participant-style reference are poor defaults for uninterrupted music. Client reports should be observations, not an implicit room clock. Avoid importing its thresholds or assuming RTT symmetry. Adopt explicit seek versus incidental position distinction, capability negotiation, reconnect reconciliation and separate drift thresholds. Verify independently matched recording assets rather than merely showing filename/duration disagreement.

### 3.2 Snapcast — timestamped audio distribution and DAC-aware correction

**Verified source:** [R5–R8]. The binary protocol starts with client hello, server settings and codec header; encoded audio chunks have timestamps. Periodic time exchanges estimate server-relative offset from both directions. `client/time_provider.cpp` maintains a 200-entry offset buffer and uses its median; it resets stale history following a gap exceeding one minute. The clock exchange assumes roughly symmetric network paths.

`client/stream.cpp` is the most useful audio-engine reference. `Stream::getPlayerChunk` accounts for the target buffer duration and supplied `outputBufferDacTime` when estimating age. Hard synchronization can output silence before the intended time; when the chunk is not usable the caller can return silence. Multiple error windows drive escalation, with source thresholds including median errors of 2/5/50 ms on different windows plus a large instantaneous-error path. Small sustained deviations change the number of consumed frames, bounded by a sample-rate correction of about 500 ppm in that path. `setRealSampleRate` converts rate error to a frame correction interval. These are properties of the inspected implementation, not recommended WAN thresholds.

The project describes a server that captures PCM and fans out encoded audio over TCP; supported codecs include FLAC and Opus. Its README reports typically less than 0.2 ms deviation [R5]; no independent reproduction here.

**Interpretation:** use DAC/presentation timestamps, audio buffers, short/long observation windows, output silence and bounded correction as concepts. A common PCM stream would solve much of the exact-asset problem but add centralized decoding/transcoding, per-listener egress and potentially complex media rights. Musicat already has direct delivery and cache reuse; a control-only protocol is preferable for its social feature. Do not confuse a sample-drop/duplication controller with bit-perfect playback. The source is GPL-3.0-or-later; do not copy the implementation without license review.

### 3.3 Jellyfin SyncPlay — authoritative group and scheduled start

**Verified source:** [R9–R11]. `SyncPlayController.cs` has a SyncPlay access policy and request endpoints. `TimeSyncController.GetUtcTime` returns reception/transmission UTC stamps for offset estimation. `SyncPlayManager.cs` keeps mappings from sessions to groups, active user counts and a per-group lock with a higher-priority global groups lock. `JoinGroup` checks queue access. `Group.cs` validates queue items and checks all users' access before replacing the queue; uses a playlist-entry identifier when issuing commands; includes position ticks and a server time. `UpdatePing` clamps member reports, and `GetHighestPing` derives a group delay input.

`WaitingGroupState.cs` uses member readiness/buffering to determine when playback resumes. One inspected branch schedules resume using twice the largest reported ping with a default floor. Current `Group.cs` has a 30 s default wait deadline, using monotonic elapsed ticks; repeated buffer reports do not indefinitely extend the deadline. `SyncPlayManager` has a one-second wait sweep. `jellyfin-web`'s `PlaybackCore.js` converts timestamps, reports ready/buffering with queue item identity and checks duplicate commands. Its preferences include a 60 ms lower speed-correction threshold, 3 s upper threshold, a 1 s correction duration and 400 ms skip threshold; periodic correction is disabled by default in the inspected preferences. Treat these settings as video-player trade-offs, not music recommendations.

**Reported upstream issues:** #17078 describes lingering sessions on silently dropped sockets; #17864 describes waiting deadlocks; #18121 describes a later client compatibility failure ending in forced group pause [R19]. Issue descriptions are not independent proof of present branch behavior. The current source contains explicit timeout handling; do not generalize older reports to every release.

**Interpretation:** Jellyfin is the closest reference for Musicat's control architecture. Adopt authoritative queue identity, timestamped commands, access checks, local clock conversion and explicit readiness. Improve distributed durability beyond in-memory group locks, avoid indefinitely gating a room on late joiners, and make continuous audio correction capability-aware. Jellyfin server and web repository license files are GPLv2; confirm per-file terms before code reuse.

### 3.4 Supabase Realtime — actual transport internals

**Verified source:** [R12–R15]. `lib/realtime_web/channels/realtime_channel.ex` checks join rate and tenant/channel limits, validates token and authorization context, assigns channel policies, optionally replays messages and subscribes to the tenant topic. Presence and Postgres CDC are separate handling paths. Official documentation distinguishes client broadcast, REST broadcast and database-originated broadcast (WAL-driven). Presence is a merged connected-client view, not durable membership; the docs discourage frequent presence updates. Channel policy decisions are cached and refreshed on join or new JWT; the security documentation specifically warns about revocation latency. Never treat the broadcast ACK as proof of a durable room commit or recipient playback.

**Interpretation:** use a private, server-published event topic plus durable snapshot and commands. Allow clients to publish only restricted presence/telemetry where necessary; do not grant room-state publish privileges. Supabase is a transport option, not a replacement for session authority, sequencing or clock calibration. Its server repo is Apache-2.0.

### 3.5 Other standards and systems

- RFC 5905 (NTP) specifies four-timestamp offset/delay estimation and filtering [R16]. Borrow the math, not the full system clock synchronization daemon.
- Web Audio API provides context/output time correlation through `getOutputTimestamp`, distinct from graph time [R17]. Relevant if Musicat still has webview playback; a native backend needs an equivalent trustworthy presentation-position capability. No claim that every webview exposes it.
- Cloudflare Durable Objects document a per-object coordination model and hibernatable WebSocket server [R18]. Suitable alternative to a long-running room service, but waking/persistence, timers and location need benchmarks. Not source-audited here.
- Redis Pub/Sub explicitly has at-most-once delivery; Streams can retain messages [R20]. Pub/Sub alone cannot be a recovery log or a leader election protocol. WebRTC data channels offer ordered/unordered and full/partial reliability [R21], but do not solve authorization or state convergence.

## 4. Architecture and invariants (proposal)

```mermaid
flowchart LR
  A[Desktop A] -->|Authenticated command / clock probe| C[Room authority]
  B[Desktop B] -->|Authenticated command / clock probe| C
  C -->|Atomic revision and outbox| D[(Durable room store)]
  D --> E[Private event transport]
  E --> A
  E --> B
  A -->|Resolve recording and authorize| M[Musicat media API]
  B -->|Resolve recording and authorize| M
  M -->|Independent authorized URLs| A
  M -->|Independent authorized URLs| B
  A -->|Range fetch / cache| R[(R2 / CDN)]
  B -->|Range fetch / cache| R
```

Separate four concerns: control (mutations), event distribution, time estimation, and media data. Clock probes must reach the authoritative clock domain, not merely a nearby relay. The client player exposes its capabilities and owns local audio operations; authority never waits on a decoder in its transaction. A slow HTTP fetch cannot block group commands.

Invariants:

1. Exactly one logical writer per room at a time. Serialize commands using a DB row lock/transaction or a fenced room actor. Client/host clocks do not determine ordering.
2. Every accepted durable change has an increasing `revision`. `room_epoch` changes on authority clock-domain discontinuity/recovery; `membership_epoch` changes when subscription access must be revoked. A timeline generation increments on seeks, skips, new assets and other discontinuities. Epoch/revision are compared lexicographically under explicit generation rules; stale epochs are ignored.
3. Queue order, active queue entry, recording reference, canonical timeline, and scheduled transition are committed atomically as appropriate. The same song may occur repeatedly under distinct entry IDs.
4. All devices derive target position from the same anchor and schedule; do not accumulate position by adding interval ticks. A report of local drift cannot advance the queue.
5. No untrusted caller can publish authoritative state, assume a role, obtain another user's media URL or affect a room after revocation.
6. Reconnect is snapshot-first; delivery may be duplicated, missed or delayed. Exactly-once logical command effects come from application idempotency, not the socket.
7. An accepted command means durable commit, not successful audio output. Distinguish accepted, prepared, scheduled, playing and locally degraded.

### State ownership and clock domain

For the initial transactional implementation, use the primary database clock as the shared time authority, with a thin authenticated probe endpoint that reads the primary clock, timestamps close to the actual DB operation and measures/estimates processing uncertainty. Use `clock_timestamp()` rather than a transaction-start timestamp when sampling wall time. Ensure all scheduled deadlines are generated by that same domain; do not mix edge-worker wall clocks with database deadlines without a measured mapping. An initial probe can return the same DB timestamp for both server stamps when using a single read; include service and DB round-trip in measured uncertainty. Better: a pinned authority service timestamps both receipt and transmission and owns a monotonic clock mapped to a persisted time domain; database commits use its anchor. Benchmark both before freezing implementation.

A dedicated service should use monotonic elapsed time internally with a stable epoch mapping; persist enough wall-time reference for recovery, detect wall steps and clock-domain switches, and fence old processes. For DB-backed mode monitor primary wall-clock discontinuities/failover; increment room epoch and re-anchor/pause on uncertainty. Never assume `Date.now()` or a remote proxy's HTTP Date header is accurate. Persist integer milliseconds or microseconds with named units; use monotonic local duration arithmetic, not browser timers as clocks.

## 5. Clock synchronization and scheduled playback

### 5.1 Four timestamps

Let `t0` be local request transmission, `t1` authority receipt, `t2` authority response transmission and `t3` local reception, all in consistent units within their respective clock domains. Local timestamps are monotonic (with a fixed arbitrary origin). Define offset as server minus client:

```
network_rtt = (t3 - t0) - (t2 - t1)
offset = ((t1 - t0) + (t2 - t3)) / 2
estimated_server_now = local_monotonic_now + offset
local_deadline = server_deadline - offset
```

For a numeric example, local send 1000 ms, server receive 1080 ms, server send 1090 ms, local receive 1050 ms: RTT = 40 ms, offset = 60 ms. A server deadline 2000 maps to local time 1940. If one-way delay is asymmetric by 40 ms, the offset can be biased by 20 ms. More samples cannot remove stable asymmetry. For nonnegative one-way delays, half RTT bounds the sample offset error before timestamp and oscillator uncertainties; it is not a guaranteed bound on actual audio skew. This math is based on NTP [R16].

**Estimator proposal:** burst 8 probes at join (stagger 100–250 ms); allow playback after at least 3 valid probes and adequate confidence. Retain 16–32 recent observations; favor lowest RTT samples, use robust median of low-delay candidates, reject mismatched nonce, negative RTT, long processing or impossible jumps. Repeat every 10–30 seconds while active, jitter the schedule; burst after resume, network change or clock jump. Keep sample age, minimum RTT, recent jitter and confidence. Use a bounded fit of offset versus monotonic time to estimate skew only with enough samples. Slew small mapping changes instead of jumping already armed deadlines; re-arm for material changes before a guard window or explicitly rejoin if uncertainty exceeds budget. Avoid media connections or congested paths for clock probes where possible. Mark probes across service/DB boundaries as less precise. Never let client-reported timing determine privileges or arbitrary global delay.

A crystal at 100 ppm accumulates 6 ms over 60 s; two devices with opposite 100 ppm errors may diverge by 12 ms per minute even if initially aligned. NTP offset discipline alone does not correct independent sound-card sample clocks.

### 5.2 Timeline representation

Represent the active timeline with `entry_id`, `asset_revision`, `anchor_position_ms`, `anchor_server_ms`, `playing`, `generation`, duration, and optional scheduled next state. For stable playing state:

```
expected_position(S) = clamp(anchor_position_ms + (S - anchor_server_ms), 0, duration_ms)
```

For paused state return anchor position. For a future transition, evaluate the *old* timeline until the effective deadline, then switch to the *new* one. Never use a future play anchor to extrapolate backward before start. A single snapshot must include both current state and pending transition. If transitions overlap, the server must either reject or supersede the prior one explicitly; clients cancel old scheduled callbacks by generation/revision checks. Only one pending transport transition in v1, with safety pause and skip having specified supersession rights.

When scheduling pause at T, compute the old timeline position at T (not at command receipt). For seek, define the desired position at T. Late play/seek recipients compute the position at their actual future output start, not at the stale deadline. Paused late joiners seek and remain paused. Track-end clamps at duration and does not locally roll into an unconfirmed queue item.

### 5.3 Command lead and readiness

A future deadline buys enough time for fanout and local scheduling. Separate cold media preparation from the final scheduling lead. Proposed initial lead for warm playback: `clamp(max(250 ms, p99_recent_delivery + p95_local_schedule_margin + clock_uncertainty + 50 ms), 250 ms, 1500 ms)`. Use server-observed delivery receipts and bounded telemetry; a new room starts conservatively around 500–750 ms. Per-device decode readiness is reported separately. No universal delay number will be optimal for all regions.

Prepare a new generation by resolving a single asset and prebuffering on all eligible active devices. `READY` must refer to the correct generation and say the decoder is initialized, target is seekable, buffer target is satisfied and output device is prepared. A bounded 3–5 s readiness deadline is a proposed starting point; cold long-seek paths may need more, with clear UI. A missed deadline excludes that listener from the current barrier and marks them catching up. The default mode never pauses existing listeners just because a new device joins. Optional strict pause-for-all mode, if desired later, needs a bounded policy and controller consent.

For normal end-of-track, the authority preannounces the next entry and commits its transition ahead of the boundary. In DB-first mode use a durable due-transition job and conditional execution, not a client-ended event or best-effort edge timer; a continuously operating scheduler may be necessary for gapless behavior. Do not claim gapless room playback until measured. Preload upcoming media in the existing engine. Avoid independent autoplay, crossfade and local silence trimming in v1. Future crossfade must be part of the shared timeline with two assets, aligned envelopes and transition generation.

## 6. Audio-engine contract and drift correction

The engine must expose: precise position at known local monotonic time, estimated audible/presentation position with uncertainty, buffered ranges, prepare/seek/flush, scheduled play and pause (where available), rate/time-stretch capability, device change and underrun notifications. Adapter operations must be cancelable and tagged with room epoch and timeline generation. An async result from the previous song must never start playing the old song.

Maintain separation between decode cursor, queued samples, OS render position, actual presentation position and UI progress. Where only decode position is available, subtract estimated queued audio duration and label confidence low; do not double-subtract latency if the engine already reports presentation time. For scheduled output at local T, submit early enough for backend buffering or schedule sample frames against its clock. Bluetooth/device DSP can add opaque and variable delay: calibrate if feasible, expose device class metrics, and avoid guaranteeing acoustic synchronization on unsupported hardware. Use `getOutputTimestamp` only where implemented, not as a universal media-element solution.

Define error `e = target audible position - actual audible position` at the same local monotonic timestamp. Positive means behind and should accelerate. Measure locally roughly 4–10 Hz, filter short-term noise, avoid unnecessary network updates. Example starting policy (all thresholds unvalidated):

| Condition | Local action |
|---|---|
| Absolute error < 35 ms, confident | No action; settle rate to 1.0 |
| 35–120 ms sustained for 0.5–1 s | Gentle pitch-preserving correction if supported |
| 120–250 ms sustained | More aggressive bounded correction or seek if predicted convergence is too slow |
| >250 ms sustained, >500 ms immediate, wrong entry or seek generation | Mute/fade briefly, accurate seek, prebuffer and restart on a computed future position |
| Uncertain clock, buffering, output changed | Recalibrate or catch up; do not chase noisy position |

Example proportional controller: `rate = clamp(1 + e_ms / recovery_horizon_ms, 0.995, 1.005)` with a 10–20 s horizon, entry/exit hysteresis (e.g. 50/25 ms), rate slew limit and a seek cooldown of 2–5 s except for explicit seeks or wrong entries. A 100 ms lag at +0.5% takes roughly 20 s to correct; a 250 ms lag takes 50 s. Thus bounded rate correction alone cannot quickly repair large errors. For persistent oscillator error a narrower resampling correction or a carefully bounded integral term may be appropriate after tests; prevent integral windup. Do not reset rate on every report or continuously seek around a threshold. On pause, seek, route change, disconnect or solo exit, clear integrator and restore nominal rate.

Audio quality policy: pitch-preserving time stretch can introduce artifacts, whereas sample-rate changes shift pitch and are not bit-perfect. Lossless source delivery does not guarantee untouched PCM. A strict bit-perfect mode should disable continuous correction and accept more drift or occasional explicit resync; make this trade-off visible rather than promise both. Test at 44.1/48/96 kHz, exclusive/shared modes, Bluetooth, USB and built-in devices. Keep volume/EQ/normalization local unless a shared setting is explicitly introduced; account for their DSP latency.

## 7. Exact recording and asset identity

A musical work, a performed recording, a release/master/edit, a provider identifier and a byte asset are not interchangeable. Shared playback must bind to a specific *timeline*, not just a catalog record. Keep existing Musicat upload IDs as the initial exact-source identity, and add immutable asset version where a file can be replaced. A later recording-identity architecture can map aliases onto approved timeline-equivalent assets without changing queue identity.

| Evidence | What it proves / does not prove | Room admission |
|---|---|---|
| Same immutable asset ID and verified content digest | Same byte content if digest is checked; decode output still depends on engine | Allowed |
| Lossless encodes of identical canonical PCM | Same decoded samples after explicit format/channel normalization, if verified | Allowed after verification |
| Transcoded streaming rendition | May differ by encoder priming, padding, sample rate or silence; requires explicit mapping | Allowed only after timeline validation |
| MusicBrainz recording ID or ISRC | Useful identifiers for discovery; not a guarantee of identical master or cut | Candidate only |
| Fingerprint plus duration | Strong recording evidence; can match portions/edits and does not establish exact sample alignment | Candidate only |
| Title, artist, album, duration | Weak and ambiguous; duplicates/remasters/live versions | Never sufficient |

Proposed `PlaybackAssetRef`: upload ID, immutable version, recording/timeline ID if available, content digest or trusted manifest, canonical duration, asset timeline origin and rendition mapping. The server selects the ref; clients return the actual resolved version in `READY`. Enforce all user permissions on each media resolve and relevant queue mutation. If a track is replaced, don't mutate the asset of an already scheduled generation: preserve version where authorized or cancel the generation explicitly. Shorter/longer cuts must not appear to be synced after a matching opening.

For cross-provider validation later: compare duration with codec-delay corrections; examine recording version, artist and release evidence; align waveform/fingerprint landmarks at start, middle and end; quantify offset, residual error and clock slope; reject ambiguous or non-linear alignment. Chromaprint-style similarity is a candidate retrieval tool, not a sample-exact equivalence test. Use a reversible reviewed mapping with evidence and provenance. Do not build this inside Listen Together; coordinate with `recording-identity.md` and the playback/lyrics architecture.

All canonical positions refer to music after codec priming/padding normalization. A mapped rendition may have `asset_pos = canonical_pos + offset` (or an explicitly validated affine transform); don't accept arbitrary warps in v1. Timed lyrics should use canonical playback position after mapping; the displayed line should track the listener's actual audible audio, while the room UI may show the shared target. Listening statistics should reflect actual listening, not merely the room clock.

Media rights are independent of code licenses: a room invite grants no recording access; enforce owner/private-track policy and applicable streaming rights for each user. Do not send raw provider URLs or credentials through room events. If a listener cannot access an item, report a safe reason and skip locally or reject the queue mutation under the chosen policy; never substitute or disclose restricted titles/artwork. Default v1 policy: only room-visible assets playable by all current members may be enqueued, and new joins are validated against visible queue and current asset. Recheck when access changes. If one member loses permission mid-track, stop that device and rotate room access as necessary; other authorized listeners may continue. A signed URL already issued cannot generally be instantly recalled by deleting a DB membership row. Establish short TTL, refresh authorization, cache rules, and revocation guarantees; if strong immediate access termination is required, direct signed URLs alone are insufficient. Already downloaded audio cannot be retroactively recalled.

## 8. Session membership, permissions and distributed consistency

Distinguish the durable account grant from an ephemeral connection and playback-ready device. Proposed logical entities (not migration SQL; inspect existing schema first):

| Entity | Essential fields / purpose |
|---|---|
| `rooms` | UUID, lifecycle, controller/owner policy, room epoch, membership epoch, revision, active/pending timeline, queue version, updated time |
| `room_members` | Room/account, role, grant status, grant version, join/revoke timestamps |
| `room_devices` / lease store | Opaque device/session ID, account, connection generation, last server-observed heartbeat, ready generation, capabilities, expiry |
| `room_queue_entries` | Stable entry UUID, room, immutable asset ref, order, creator, optional tombstone |
| `room_commands` | Room, actor, idempotency key, request hash, resulting revision, outcome, retention deadline |
| `room_events` / outbox | Epoch, revision, kind, safe payload, commit timestamp, publication status when needed |
| `room_invites` | Scoped random token digest, expiry, use limit, creator, revocation |

Persist durable membership and command ordering. Device heartbeats/readiness can initially use a lightweight API/store with coalescing; avoid writing frequent updates into a broadly subscribed table or mixing heartbeat updates into durable room revisions. Presence is a UI hint only. Choose authenticated stable device identifiers bound to the current account, and generate a connection incarnation each time to fence a stale socket. Decide whether simultaneous devices for one account are allowed; proposed default one active audio renderer per account per room, other devices can explicitly take over. Keep existing Musicat role semantics unless product owners approve change. A role matrix can map existing roles to `invite`, `kick`, `transport`, `queue_edit`, `transfer_control`, `close` and `read`. Enforce each at the authority, not in buttons.

Invite tokens should have sufficient entropy (at least 128 random bits for link tokens), expire and be rate-limited; hash at rest. If short manual codes are supported, make them short-lived with aggressive rate limiting. Room UUID is not an authorization credential. An authenticated join first checks invite/grant and media access, then creates device lease, returns a topic generation and snapshot location. Avoid accepting an account ID/role from a client payload. Bound room size, queue length, name length, message size and concurrent joins. Jellyfin's group-name DoS advisory [R22] illustrates why seemingly harmless fields also need limits.

Heartbeat every 10–15 s with jitter, suspect after 30 s, expire after 45–60 s (proposal; test suspend and mobile behavior). A real lease expiry is authority-clock based; explicit leave ends the lease immediately. Reconnect may replace the incarnation and reuse a valid membership grant, but must always reauthorize. A `READY` from an expired device or old generation is ignored. A host disconnect does not automatically pause playback or transfer authority: the backend continues the committed timeline. Proposed host privilege transfer: after a 30–60 s grace window, either choose a previously designated eligible controller by deterministic server policy or let the room continue without transport control until the host returns. If host-only policy is desired, use explicit transfer; never allow a random socket to elect itself. On last device departure, keep a bounded idle grace, then pause/close and expire private ephemeral room state.

### Immediate control revocation vs channel revocation

Supabase docs [R14–R15] explicitly describe cached channel policies. Recheck live membership and role inside every authoritative mutation, snapshot fetch and media URL request. For removal, ban or sensitive privilege change, atomically increment `membership_epoch`, revoke grants and switch to a new unpredictable private topic such as `room:{id}:{membership_epoch}:{nonce}`. Stop publishing sensitive payloads to the old topic immediately. Remaining clients reauthorize and discover the new topic using an authenticated fetch or a non-sensitive invalidation on the previous topic (no new topic secret, queue or member details). Old queued messages and cached data may still be visible; make the documented cutoff precise and prevent outbox publishers from emitting stale sensitive events after rotation. A DB trigger broadcast should only publish a safe envelope to the currently authorized generation; do not send old outbox payloads to new generations unless revalidated. A custom coordinator can actively close revoked sockets, but also needs per-command authorization and fencing.

Use a short JWT lifetime as defense in depth, not the sole mechanism. Private-channel RLS must constrain receive rights to active membership, topic generation and appropriate extension; disable public Realtime access if compatible with existing application needs. Deny client inserts/broadcasts to authoritative event topics. Avoid exposing service-role credentials. Monitor whether existing Musicat channels share naming or access policies; do not change them without migration review. Redact tokens, raw private metadata, IPs and signed media URLs from logs; avoid retaining high-rate position telemetry indefinitely.

### Multi-instance authority

DB-first mode: acquire room row lock, revalidate grants under consistent locking order, validate expected revision and operation, update state and event/outbox atomically, commit; publish only committed revision. Membership revocation must serialize with commands or use an equally strong version check. Never hold a DB lock while fetching media, waiting on a socket or calling provider APIs. Use an outbox/trigger that can survive publish failure; deduplicate by event ID and retry safely. A state commit that has no corresponding live event must still be recoverable through snapshot fetch.

Dedicated actor mode: route one room to one owner/region; acquire a fenced lease in durable storage with monotonically increasing term. Every persistent write checks that term; a stale owner cannot mutate after failover. Do not allow a Redis TTL lock without fencing to act as sole authority. On restart, read snapshot and committed pending state, rebuild timers, establish clock mapping and announce a new epoch if continuity is uncertain. During DB partition reject mutations (availability trade-off); the old committed audio timeline may continue briefly, but do not accept independent histories from multiple leaders. In a regional failure migrate a whole room, not individual participants to competing clocks. Verify persisted command dedupe survives restart and epoch change.

## 9. Wire protocol and shared queue (proposal)

The following is a documentation-level contract, not executable implementation. Version it independently of transport. Use explicit integer units, schema validation, bounded payloads and stable enums. JSON v1 is sufficient. Authentication is in the transport/API layer; actor identity comes from authenticated context.

| Message | Direction | Key fields / behavior |
|---|---|---|
| `HELLO` / `JOIN` | Client → API | protocol versions, device incarnation, capabilities; access validation |
| `SNAPSHOT` | API → client | room/epoch/membership epoch, revision, timeline + pending transition, queue, permissions for requester, clock domain |
| `CLOCK_PROBE` / `CLOCK_REPLY` | Client ↔ authority | nonce, t0 echo, t1/t2, clock-domain ID |
| `COMMAND` | Client → authority | command ID, expected revision or queue version, type, bounded payload |
| `COMMAND_RESULT` | Authority → initiator | committed revision, outcome/error, optional safe conflict snapshot |
| `STATE_CHANGED` | Authority → room | revision, previous revision, generation, full small state or typed patch |
| `PREPARE` / `READY` | Both | target entry, generation, preparation deadline; device readiness and capability result |
| `BUFFERING` / `HEALTH` | Client → authority | generation, buffer/clock/position quality, rate-limited observation |
| `HEARTBEAT` / `ACK` | Both | lease incarnation, last applied revision, optional timing receipt |
| `RESYNC_REQUIRED` / `ACCESS_CHANGED` | Authority → client | minimal hint; reauthorize/fetch authoritative snapshot |

Illustrative event (IDs symbolic, times example milliseconds in one authority domain):

```json
{
  "version": 1,
  "type": "STATE_CHANGED",
  "room_id": "room-uuid",
  "room_epoch": 3,
  "membership_epoch": 8,
  "revision": 42,
  "previous_revision": 41,
  "generation": 17,
  "committed_at_ms": 1890000000000,
  "pending_transition": {
    "kind": "PLAY",
    "effective_at_ms": 1890000000600,
    "entry_id": "queue-entry-uuid",
    "asset_id": "upload-uuid",
    "asset_version": "immutable-v1",
    "position_ms": 75000,
    "playing": true
  }
}
```

A full snapshot would additionally contain the pre-transition timeline, current queue and duration, permissions and any relevant preparation barrier. Do not expose private grants of other members. Commands include play, pause, seek, next, previous, enqueue, remove, move, clear, set shuffle/repeat, join/leave, invite/revoke and role transfer. `SEEK` references current entry/generation and a clamped target. A stale scrubber request cannot seek the new track. Debounce scrub UI and send the final seek rather than every pointer event. Control commands use explicit `PLAY` or `PAUSE` (not ambiguous toggle), and idempotency keys must not be reusable for different payloads. A duplicate accepted command returns the previous result, even if later state has advanced; validate current access before exposing cached result. Do not replay stale commands after a reconnect without explicit user intent.

### Queue ordering and conflicts

Use server-serialized queue operations with stable entry UUIDs and `queue_version`. A simple ordered list or integer ordinals is adequate for small rooms (e.g. initial cap 500 entries); use an atomic reorder transaction, not CRDT complexity, until workload justifies it. Client requests move entry X before/after entry Y rather than only by index. Reject if the anchor no longer exists or version is stale; the client can refresh and ask the user to retry or safely rebase a clearly commutative operation. If two users enqueue concurrently, commit order defines canonical order; duplicate command ID produces one entry, while intentional repeated tracks produce distinct entries. Removing the playing entry requires a defined atomic skip/stop policy. Shuffle order is generated and committed by authority (or deterministic versioned seed plus fixed item set); clients never shuffle independently. Repeat-one, repeat-all, queue-end behavior, and previous-item threshold are server rules. Persist the realized order when mutations occur. Queue edits must not invalidate an already armed next transition silently; supersede explicitly or forbid edits inside the transition guard window.

### Reconnect and snapshot race

1. Authenticate, refresh membership/grant, establish connection incarnation, and subscribe to the current topic; begin buffering revisioned events without applying them.
2. Fetch a fresh authoritative snapshot after subscription establishment. The store must provide a consistent queue/timeline revision (single transaction or equivalent). If epoch changed, discard old buffers and resubscribe.
3. Apply only matching-epoch events after snapshot revision; ignore duplicates, detect missing `previous_revision`, resnapshot on gaps, conflicting payload, overflow or unknown required version. Use bounded buffering with timeout. For full-state events later, explicitly define when they supersede missing patches; don't infer.
4. Estimate clock again, resolve current asset, seek and prebuffer at expected future position, and start only on the current generation. If timeline changes during resolve, cancel and restart using new target. No need to pause the room.
5. Compare periodic authoritative revision watermarks or fetch lightweight head revision (e.g. 10–30 s jittered and on focus) to detect the case of a lost final event with no later gap. On repeated timeouts reconnect with exponential backoff and jitter; distinguish auth rejection, room closure, network loss, provider denial and incompatible client.

Proposed control outage behavior: retain last committed timeline for up to 30 s (only while authorization/lease remains valid and asset is authorized). Display reconnecting and disable group controls. Pause at grace expiry, known track boundary or uncertainty threshold; never autonomously advance. No new playback after known revocation. For private assets with stricter requirements, shorten or eliminate grace. A solo-mode exit is explicit and stops applying room events. On reconnect don't restore stale UI actions or issue a second scrobble simply because correction involved a seek. Dedupe listening sessions with stable user/entry/play-instance identity and count actual audibly played time, not jump distance.

## 10. Transport and infrastructure alternatives

These are architecture choices, not measured rankings. Supabase Realtime uses WebSockets itself: the real comparison is managed pub/sub versus an application-owned authority and socket lifecycle.

| Architecture | Ordering / recovery | Time and operational profile | Decision |
|---|---|---|---|
| Supabase Postgres Changes only | Durable row source, live notifications not a substitute for snapshot or application revisions | WAL/authorization overhead; state write per action; simple but not ideal for clock/telemetry | Useful low-rate prototype, not preferred event plane |
| Supabase client Broadcast/Presence only | No durable mutation authority; reconnect needs separate source of truth | Low setup, low-latency distribution; permission cache and message limits | Reject as sole state mechanism |
| Postgres transaction + private Supabase Broadcast + authority clock endpoint | Durable revisions, server-only publication, snapshot recovery; database-originated path uses WAL | Least new infrastructure; time and publish delay must be measured; topic rotation for revoke | Proposed initial candidate |
| Dedicated WebSocket room service + Postgres | App owns ordering, clock probes, fanout, revocation, replay; requires fencing and persistence | Can time-stamp at service, schedule accurately and close sockets; operations, routing and failover burden | Preferred if initial candidate misses gates; viable from outset if measured necessary |
| Cloudflare Durable Object per room + WebSockets | Single logical coordination location; persist state and recover timers, no reliance on in-memory-only state | Hibernation can cut idle cost; wake/region/DB authorization coordination complexity | Benchmark alongside dedicated service, especially given existing R2 (not a reason by itself) |
| Redis Pub/Sub or Streams behind socket gateways | Pub/Sub lossy; Streams retention/replay possible; neither provides room authority by itself | Additional infrastructure, useful for distributed gateway fanout if needed | Later scaling tool, not required for friends rollout |
| Peer-to-peer WebRTC data channels | Need separate authority, recovery, membership and signaling; mesh grows with N | NAT/TURN, coordination, uneven paths; useful for voice/data channels, not this small control workload | Defer |
| Central encoded audio relay (Snapcast-like) | One media timeline, per-client timed buffering | Highest media-path control, new egress/transcode cost and entitlement questions | Separate multiroom/live use case |
| HTTP commands + SSE notifications | Reliable live ordered stream per connection, application recovery needed | Simple server-to-client feedback; HTTP clock probes/commands separate; browser constraints | Legitimate fallback if socket path problematic |

### Cost and scaling model

Keep control traffic independent of library size. A 1,000,000-track catalog is not a million room rows: each room references only its queue and assets. If `R` rooms have `N` active devices each, `c` committed room events per second, and `h` unicast health reports/device/s, approximate fanout deliveries as `R*N*c` and report ingress as `R*N*h`. Broadcasting each device's high-frequency report to all would scale as `R*N*N*h`; do not do this. Example 1,000 rooms × 5 devices × 0.2 commands/s = 1,000 recipient deliveries/s plus 5,000 sockets; one room watermark every 20 s adds 250 deliveries/s; one heartbeat per 15 s adds ~333 ingress/s. These are illustrative message flows, not provider billing counts. Probe request/response, subscription reconnects, receipts, other app traffic, and billing rules add load. If the average event payload were 600 bytes, 1,000 deliveries/s is roughly 0.6 MB/s payload before envelopes/TLS, or ~52 GB/day at sustained load; queue snapshots and media traffic are separate. Cache snapshot reads carefully; do not leak a snapshot across membership generations.

Supabase's published limits [R23], accessed 2026-12-07, include 200 concurrent connections/100 messages per second on Free and 500/500 on default Pro; the listed Pro without spend cap and Team values are 10,000/2,500. The documented configuration may change, and exact project limits and what counts toward throughput must be checked. Presence rates are separate and lower on some plans. Do not assume the example workload fits a project just because the socket count does. The same docs describe finite replay retention and request limits (72 hours, up to 25 replay messages in the displayed table); verify availability for the selected broadcast origin and SDK, and do not make recovery depend on that feature. Measure and budget all Musicat Realtime uses together. A dedicated service cost depends on active sockets, bandwidth, CPU, regions, DB writes and ops staffing; a Durable Object cost additionally depends on requests and active duration. No verified cost winner without usage and pricing measurements.

At scale shard by room ID, co-locate authority with primary state where possible, route geographically distributed listeners to the same logical authority, and keep media on CDN/R2. Per-room queues and idempotency retention need bounded storage and cleanup. Establish backpressure: coalesce telemetry, bound outgoing buffers, disconnect lagging sockets and resnapshot; don't silently discard authoritative transitions without forcing resync. Use rate limits and quotas per account/device/room. Monitor reconnect storms with jittered backoff, circuit breakers and gradual recovery. Load test small many-room workloads and large hot rooms separately. Initial proposed cap: 10 active audio devices per room, 500 queue entries, bounded room/event payload size; not an upstream limit or permanent product requirement.

## 11. Security, correctness, and UX failure matrix

| Failure | Required result |
|---|---|
| Clock jump, sleep, resume | Invalidate estimator/armed callbacks, re-probe, catch up; stale timestamps cannot restart audio |
| Late/missed command | Project target to actual output time; gap/snapshot recovery; last-event watermark detects missing tail |
| Reordered/duplicated messages | Epoch/revision check; idempotent mutation; no duplicate entry or transition |
| Host exits / app crashes | Committed timeline stays authoritative; role policy and lease expiry, no spontaneous election |
| Listener stalls / misses Ready | Bounded barrier; local catch-up; rest of room not indefinitely paused |
| Database commit succeeds, broadcast fails | Outbox retries or snapshot/watermark repair; no phantom rollback |
| Database unavailable | Reject mutations; bounded degraded playback; no split-brain |
| Actor dies after scheduling | Persist deadline and old/new timelines; rebuild timer, fence stale actor, re-anchor if clock uncertain |
| Signed URL expires during playback | Refresh under live access check, resume same version/range; local catch-up if underrun |
| Asset deleted/replaced / wrong rendition | Explicit unavailable result; cancel current prep if invalid; never silently substitute |
| Membership revoked with live socket | Deny all new commands/resolve/snapshot; rotate topic or actively close socket, no new sensitive publication to old generation |
| Unsupported rate/seek/audio API | Declare capability; bounded local hard resync or refuse synchronized playback if correctness cannot be achieved |
| Crossfade/trim settings differ | Override only in room mode according to explicit shared settings; restore solo preferences on exit |
| Account uses two devices | Fenced takeover or approved multi-device policy; stale leases do not hold readiness barrier |

User experience should show connecting, preparing, scheduled, synced, catching up, reconnecting, unavailable or access revoked, without displaying misleading millisecond precision. Use a visible controller/queue attribution and explain unavailable assets without leaking protected metadata. Volume and playback device selection stay personal. Provide an explicit leave and optional manual resync action. A participant may locally mute; local pause behavior must be explicit (either request room pause if permitted, or locally stop following and catch up when resumed). Avoid silently turning local OS media key callbacks into global commands after a room-applied state change; tag player operations with origin to prevent feedback loops.

## 12. Measurement plan and proposed acceptance criteria

These are engineering gates to validate, not guarantees or upstream benchmark claims. Define pairwise error using audible positions sampled at the same external time; an individual error relative to authority can be small while two devices differ by twice that amount. Report p50/p95/p99 and maxima, number of interruptions, catch-up time and separate clock/presentation uncertainty. Do not infer synchronization from two progress bars or clock probes alone.

| Metric | Initial target under normal supported WAN/device conditions |
|---|---|
| Pairwise audible skew, steady state | p95 ≤100 ms, p99 ≤200 ms; aspirational p95 ≤50 ms on calibrated wired endpoints |
| Scheduled warm play/pause/seek | p95 pairwise alignment ≤100 ms; control-to-output p95 ≤1 s |
| Warm join/reconnect | p95 catch-up ≤3 s after network recovery and ready asset |
| Healthy listener interruptions due to other member | Zero for late joins/local buffering in default mode |
| Cold prepare | Track separately; target p95 ≤5 s on test media/network, not required for warm SLO |
| Track transitions | No independent wrong-track starts; measure gap/skew separately; target p95 transition skew ≤100 ms on warm preloaded assets |
| Wrong recording playback | Zero in admission/identity corpus |
| Duplicate command effects / stale authority writes | Zero in fault-injection suites |
| Revocation | Zero accepted post-revoke control operations; no sensitive newly emitted event to old topic after cutoff; measure media-link TTL separately |
| Audio correction | No frequent oscillation or repeated seek loop; listening panel validates artifacts; report fraction of time off nominal rate |

A normal WAN test profile should be stated: RTT 20–150 ms, jitter 0–30 ms, 0–1% loss, stable device output and adequate bandwidth. Also test degraded profiles: RTT 300–800 ms, directional asymmetry, burst loss 1–5%, high jitter, bandwidth competing with FLAC downloads, intermittent TCP resets, 1–30 s partitions. No normal-profile target is promised for all degraded cases; measure recovery and correctness rather than hide failures.

### Test method

- Deterministic virtual-clock simulation for four-timestamp math, time asymmetry, clock skew ±100/±200 ppm, clock steps, old/new anchor transitions and local correction. Property tests for monotonic revisions and generation fencing, pause/seek/track-end clamping, idempotency, membership rotation and queue permutations.
- Integration tests with multiple fake players, real authority and transport: join during prepare/seek, lost final event, duplicate command before/after commit, snapshot/subscribe race, old device `READY`, cross-room command, unauthorized broadcast, expired invite, stale JWT, revoke during active stream, queue move/delete collisions, process death after commit and before publication, regional clock changes, and resume after suspend.
- Network emulation using controlled delay/loss/asymmetry (e.g. Linux traffic shaping or a test proxy); independently inject audio-device clock drift and media stalls. Run every candidate transport against identical traces. Test 2, 5, 10 and 50 simulated devices per room plus 100/1,000/10,000 active sockets across rooms, within test infrastructure limits. Measure DB lock contention, fanout delay, queue depth, wake/reconnect load, API cost and outbox lag.
- Actual audio comparison: use owned synthetic impulse/click tracks or licensed fixtures, capture simultaneous wired device outputs on channels of the same recorder or shared-reference loopback, estimate offset via cross-correlation, and repeat over 1–2 hours. For geographically separated systems use a calibrated common timing reference and characterize capture uncertainty; do not compare unsynchronized recordings as ground truth. Test Bluetooth separately with acoustic/loopback measurements. Evaluate correction quality with music fixtures and listening checks. No third-party music distribution needed for tests.
- Exact identity corpus: identical upload, lossless re-encode, encoder delay/padding, same title different artist, album/edit, studio/live, remaster, clean/explicit, local file replaced and revoked private asset. Include the known Musicat lyrics examples only when entitled; verify alignment, not just duration match.

Instrument `command_received`, `committed`, `published`, `client_received`, `scheduled`, `decoder_ready`, `output_estimate` and correction result with correlated IDs. Clock-normalized intervals must include estimator error; same-process intervals use monotonic time. Collect p95/p99 of each segment, RTT/offset uncertainty, underruns, hard seeks, time at altered rate, missed deadlines, revision gaps, outbox delay, authorization errors, active leases and reconnect attempts. Sample/aggregate telemetry and redact sensitive metadata. Distinguish local audio estimates from independent physical measurements in dashboards.

## 13. Engineering handoff and rollout gates

**Phase 0 — audit and baseline (next step, not performed):** locate current Listen Together tables, RPCs, RLS, grants, private channel topics, roles and invite flow in the actual repo; map player API (native vs legacy) and supported output timestamp/seek/rate capabilities; confirm actual asset resolver and signed-link TTL. Record branch/commit, dependency licenses and current bugs. Preserve compatible clients or negotiate protocol versions explicitly. Inspect recording identity and audio playback research before fixing asset and engine interfaces.

**Phase 1 — protocol experiment:** build a disposable test harness with synthetic assets and simulated players, not a production migration. Compare DB transaction + Broadcast (database and service-origin publication paths) versus a small dedicated authority WebSocket service, optionally Durable Objects. Measure command commit-to-delivery distribution, clock asymmetry, reconnect correctness, cost and revocation. Test DB-clock approximation against service timestamping. Choose only after measurements. If DB-first mode cannot generate reliable deadline timers or meet revocation/latency gates, adopt dedicated authority rather than layering client-side heuristics indefinitely.

**Phase 2 — minimal room semantics:** stable upload version only, host controls using existing roles, queue editing, snapshot/event protocol, local readiness, explicit join/leave, idempotency and authorization. Initially no cross-provider matches or crossfade. Add feature flag and backward compatibility plan. Validate migrations against disposable/staging records; no live migrations without approval.

**Phase 3 — timing quality:** native output-aware adapter, clock filtering, future deadlines, drift correction, next-track preload, suspend/route-change handling. Gate rate correction behind capability and listening evaluation. Test physical outputs; do not market sample-accurate playback until validated.

**Phase 4 — friends rollout and scale:** restricted room cap and upload-only allowlist; metrics and support diagnostics; load/revocation/failover tests; staged rollout. Re-evaluate transport at actual connection/message limits, p99 publication delay, clock uncertainty and hot-room lock contention. Migration path: keep API and wire envelope stable, move per-room writer using a fenced epoch transition, preserve command dedupe and state snapshot; never dual-write authoritative timelines. Rollback to legacy feature only if it is safe and compatible; otherwise disable the feature and preserve solo playback.

### Decisions needing owner review

- Upload-only first release versus provider participation; all-member queue entitlement policy versus per-member unavailable mode.
- Host/role rules, controller transfer and treatment of multiple devices per account; preserve existing product rules until clarified.
- Default non-blocking catch-up versus strict group pause; cold readiness window and reconnect grace.
- Audio correction versus bit-perfect priority; native engine scheduling capabilities and crossfade policy.
- Whether DB-clock precision and cached authorization are acceptable with topic rotation, or a dedicated room service is necessary immediately.
- Retention, observability privacy, user-visible status, licensing and media-access guarantees.

No code changes, deployments, migration SQL, credentials or production tests are included. The proposal intentionally does not declare current Musicat code deficient without inspecting it.

## 14. Source ledger and licensing

All URLs below were consulted on 2026-12-07 unless noted. Branch links are mutable. Before reuse, pin a commit, record file hashes, check SPDX/file headers and dependency licenses. This report paraphrases upstream behavior and contains original protocol proposals; it does not reproduce upstream implementations. GPL code should not be copied or linked into a distributed proprietary client without a compatible licensing decision and review. Independent implementation of technical concepts is preferable; legal review is needed for specific derivative-work questions. Apache-2.0 permits reuse with its license, attribution, modification and applicable NOTICE obligations; it includes a patent grant with conditions. Code license is not a license to stream music. No legal determination about Musicat's distribution model has been made.

| Project | License evidence | Reuse recommendation |
|---|---|---|
| Syncplay | Apache-2.0, repository README [R1] | Potentially reusable with attribution/NOTICE review; independent protocol design preferred |
| Snapcast | GPL-3.0-or-later headers in inspected files [R7–R8] | Study algorithms; no copying/embedding without review |
| Jellyfin server/web | GPL version 2 text in both LICENSE files [R24] | Reference state machine and protocol concepts; check per-file terms |
| Supabase Realtime | Apache-2.0 repo license [R25] | Use hosted or SDK/API integration; audit exact dependencies if self-hosting |
| RFCs and other services | Specifications/service terms distinct from source licenses | Use protocol ideas; evaluate provider terms separately |

### Primary sources and code navigation

- **R1** Syncplay [repository and README](https://github.com/Syncplay/syncplay) — project scope and license.
- **R2** Syncplay [`protocols.py`](https://github.com/Syncplay/syncplay/blob/master/syncplay/protocols.py) — `PingService`, state encoding and handler.
- **R3** Syncplay [`client.py`](https://github.com/Syncplay/syncplay/blob/master/syncplay/client.py#L389-L464) — seek, slowdown and global state; client factory near start. [Raw source](https://raw.githubusercontent.com/Syncplay/syncplay/master/syncplay/client.py).
- **R4** Syncplay [`server.py`](https://github.com/Syncplay/syncplay/blob/master/syncplay/server.py#L541-L655) — `Room`, `ControlledRoom`; [`constants.py`](https://github.com/Syncplay/syncplay/blob/master/syncplay/constants.py) — thresholds and update interval.
- **R5** Snapcast [repository README](https://github.com/snapcast/snapcast) — media distribution and reported timing performance.
- **R6** Snapcast [binary protocol](https://github.com/snapcast/snapcast/blob/develop/doc/binary_protocol.md) — timed chunks, time messages, codec setup.
- **R7** Snapcast [`client/time_provider.cpp`](https://github.com/snapcast/snapcast/blob/develop/client/time_provider.cpp) — offset and median filter.
- **R8** Snapcast [`client/stream.cpp`](https://github.com/snapcast/snapcast/blob/develop/client/stream.cpp#L342-L440) — output-latency-aware age, correction, silence fallback; `setRealSampleRate` earlier in file.
- **R9** Jellyfin [`SyncPlayController.cs`](https://github.com/jellyfin/jellyfin/blob/master/Jellyfin.Api/Controllers/SyncPlayController.cs), [`TimeSyncController.cs`](https://github.com/jellyfin/jellyfin/blob/master/Jellyfin.Api/Controllers/TimeSyncController.cs) — control and clock endpoints.
- **R10** Jellyfin [`Group.cs`](https://github.com/jellyfin/jellyfin/blob/master/Emby.Server.Implementations/SyncPlay/Group.cs) — queue, commands, member ping and wait deadline; [`SyncPlayManager.cs`](https://github.com/jellyfin/jellyfin/blob/master/Emby.Server.Implementations/SyncPlay/SyncPlayManager.cs) — maps, locks, wait sweep; [`WaitingGroupState.cs`](https://github.com/jellyfin/jellyfin/blob/master/MediaBrowser.Controller/SyncPlay/GroupStates/WaitingGroupState.cs#L440-L471) — readiness and scheduled resume.
- **R11** Jellyfin Web [`PlaybackCore.js`](https://github.com/jellyfin/jellyfin-web/blob/master/src/plugins/syncPlay/core/PlaybackCore.js) — preferences, buffer reports, command handling; full client time-sync and player adapters remain follow-up inspection.
- **R12** Supabase Realtime [`realtime_channel.ex`](https://github.com/supabase/realtime/blob/main/lib/realtime_web/channels/realtime_channel.ex#L72-L173) — channel join, policy, replay, subscription handling.
- **R13** Supabase [Broadcast](https://supabase.com/docs/guides/realtime/broadcast), [Presence](https://supabase.com/docs/guides/realtime/presence), [Realtime architecture](https://supabase.com/docs/guides/realtime/architecture), [database change subscriptions](https://supabase.com/docs/guides/realtime/subscribing-to-database-changes).
- **R14** Supabase [Realtime Authorization](https://supabase.com/docs/guides/realtime/authorization) — cached access policy and refresh.
- **R15** Supabase Realtime [SECURITY.md](https://github.com/supabase/realtime/blob/main/SECURITY.md) — known cached revocation and RLS behavior.
- **R16** IETF [RFC 5905](https://www.rfc-editor.org/info/rfc5905/) — NTP clock offset/delay.
- **R17** W3C [Web Audio API](https://www.w3.org/TR/webaudio/) — output timestamp interface.
- **R18** Cloudflare [Durable Objects WebSockets](https://developers.cloudflare.com/durable-objects/best-practices/websockets/) — coordination and hibernation constraints.
- **R19** Jellyfin upstream issues [#17078](https://github.com/jellyfin/jellyfin/issues/17078), [#17864](https://github.com/jellyfin/jellyfin/issues/17864), [#18121](https://github.com/jellyfin/jellyfin/issues/18121) — reported dead sessions, waits, readiness compatibility; not reproduced.
- **R20** Redis [Pub/Sub delivery semantics](https://redis.io/docs/latest/develop/pubsub/) — at-most-once; Streams alternative.
- **R21** IETF [RFC 8831](https://www.rfc-editor.org/rfc/rfc8831.html) — WebRTC data channels.
- **R22** Jellyfin [GHSA-v2jv-54xj-h76w](https://github.com/jellyfin/jellyfin/security/advisories/GHSA-v2jv-54xj-h76w) — oversized group-name DoS and published fix.
- **R23** Supabase [Realtime limits](https://supabase.com/docs/guides/realtime/limits) — plan-dependent connection/event/presence/replay limits; recheck before deployment.
- **R24** Jellyfin [server LICENSE](https://github.com/jellyfin/jellyfin/blob/master/LICENSE), [web LICENSE](https://github.com/jellyfin/jellyfin-web/blob/master/LICENSE).
- **R25** Supabase Realtime [LICENSE](https://github.com/supabase/realtime/blob/main/LICENSE).
- **M1** Musicat Engineering Notes, 2026-12-06, local project handoff, §§ Stack decision and Playback and extensibility — reported current stack and exact upload behavior.
- **M2** Musicat Lyrics Research and Handoff, 2026-12-06, local project handoff, § What the benchmark tells us — reported wrong-cut cases and benchmark limits.

### Remaining research limitations

No commit-pinned reproducible clone, runtime source instrumentation, full Jellyfin Web time-sync adapter review, complete Snapcast server and platform output backend audit, or Musicat source/schema audit was performed. Additional candidates beyond the three main upstream implementations were reviewed from primary specifications/docs and the Supabase channel source, not exhaustively audited. The comparison has no measured WAN timing, acoustic accuracy, costs or actual Musicat concurrency results. The next action is the audit and transport/player benchmark described in Phase 0/1, not production implementation.
