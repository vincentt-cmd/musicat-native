# December 7 research checked against Musicat's code

Status: December 7, 2026. Read-only review. Nothing here is approved, and nothing was changed in
code, production or the reports themselves.

The seven reports preserved in this folder
([synthesis](architecture-synthesis.md), [local-first](local-first-sync.md),
[identity](recording-identity.md), [backend](backend-architecture.md),
[audio](audio-playback.md), [recommendations](recommendations.md),
[Listen Together](listen-together.md)) studied upstream projects. None of them inspected
Musicat's code. Each says so. This page records where their proposals meet, or conflict with,
what Musicat actually has. Draft PR #13 (`docs/architecture-synthesis`,
`architecture-reconciliation.md`, stacked on this branch) covers the same ground from the
native side and records the owner's decisions of December 7. **Where the two differ, PR #13's
owner decisions win**; they are summarised in section 6.

Search, sync, identity and federated search are folded into ADRs
[0005](../decisions/0005-unified-search-across-providers.md),
[0007](../decisions/0007-background-workers.md),
[0008](../decisions/0008-catalogue-sync-and-local-cache.md) and
[0009](../decisions/0009-recording-identity.md). Audio, recommendations and Listen Together are
kept here for later milestones; they are not decision gates now.

## 1. Conflicts and defects found in code

Prioritised security findings, and where each fix stands, are in
[security-findings.md](security-findings.md).

| # | Where | What | Why it matters | Status |
|---|---|---|---|---|
| 1 | music-app `supabase/functions/media/index.ts:829,890` | Reads `track_lyrics.locked`, later upserts with `locked: false` unguarded | An owner's lock written between the two is lost | Defect. Reported to the owner; fix is product-side. Test listed in 0007 |
| 2 | music-app `schema.sql:664` | `track_removals` readable by all (`using (true)`) | Any listener can read ids of tracks another owner made private | Privacy leak. Fix by reviewed migration only. In 0008 |
| 3 | music-app `schema.sql:641-647` | `updated_at` stamped with `now()` (transaction start) | Late commits can fall behind a client's cursor | Correctness risk. In 0008, tested by S11 |
| 4 | music-app `src/lib/duplicates.ts:129` | `keepOnly` merges history and deletes other uploads | Contradicts "grouping is a view" and stable ids | Owner decision. In 0009 |
| 5 | Desktop `streamResolver.ts:117-130` | A failed SoundCloud stream silently plays a YouTube stand-in | Contradicts "no silent substitution" | Owner decided December 7 (PR #13): remove it and offer the listener a choice. Desktop change, not started |
| 6 | Desktop search | Drops a SoundCloud result matching a YouTube one within 10 s | Can hide a distinct version | Recorded in 0005 and 0009 |
| 7 | Native `cache.sqlite` listing | Keyed by provider, not account; dropped on sign-out | Safe only if every account switch goes through sign-out; not verified | In 0008 (S7) |
| 8 | Desktop `endpoints/wave.ts`, `endpoints/catalog.ts` | My Wave and Start radio call Liner's API and fall back to YouTube/SoundCloud | Conflicts with the Liner-independence milestone and with exact-recording radio | Owner decision (section 3) |
| 9 | Desktop Listen Together (`session.ts`, `listen_together_sessions.sql`) | Any member may broadcast state and take hosting; no kick; `listen_end` callable by any member | No authority; removed members may keep receiving until rejoin | Section 4 |
| 10 | Native `state/src/listening/server.rs:10` | The session server address defaults to `wss://sessions.sonorahq.org/ws` | A third party's server | Owner decided December 7 (PR #13): start from Sonora's session client on infrastructure Musicat controls, after a code review; Sonora's server stays off. Desktop and native need not share rooms |
| 11 | Legacy Tauri `useListenTogether.ts:123,250` | Public Realtime channels | A room UUID acts as a credential | Retire with the Tauri app |

Unverified, worth one check before acting: whether Musicat cover URLs in Listen Together room
events are signed links (`musicatHistory.ts:52-55`); whether production has `updated_at` and
`track_removals` applied.

## 2. Audio playback (later milestone)

**Native today:** Rodio 0.22 and Symphonia 0.6.1 (Sonora forks), CPAL 0.18, its own sink with
generation fencing (`sound/src/sink.rs:74-108`), gapless with gain at the join, loudness
normalisation to −14 LUFS, a spool file per stream, and Sonora's encrypted persistent vault
cache (`music/src/vault.rs`), which the Musicat provider does not use yet, so Musicat audio is
neither cached across plays nor downloadable (PR #13, section 8.2). No crossfade. The position is samples handed to the output, with no
device latency, timestamp or uncertainty (`engine/src/lib.rs:1217-1224`). Musicat links are
signed for 6 hours, and every seek reopens the decoder. **Desktop:** one `HTMLAudioElement`
through Web Audio, whole-file preload into IndexedDB, no gapless.

**Against the report:** the "existing engine" it treats as unknown is its own custom
candidate. **Owner decision, December 7 (PR #13):** keep this engine; measure it against the
report's targets, and compare with libmpv only if it misses one. The
report's media descriptor (asset revision, hash, expiry) has no counterpart: `play-batch`
returns only `{audio, lossless}`. Its presentation clock does not exist on either client.

**Smallest first milestone:** measure the current engine on fixed fixtures (warm and cold
start, seek, gapless accuracy, output latency by loopback), on a machine not running the search
benchmark. **Owner decisions still open:** offline entitlement and revocation, signed-link
lifetime, crossfade, quality modes, whether Desktop stays on HTMLAudio.

## 3. Recommendations (later milestone)

**Today:** `plays(user_id, track_id, played_at)` with no duration or context; Desktop records a
play after `min(30 s, max(5 s, duration/2))` of wall-clock time. Musicat Home mixes are built
on the client from `my_play_stats` and do not use Liner. My Wave and Start radio do (conflict
8). Native has no radio or recommendation code and writes no plays.

**Smallest first milestone:** no machine learning. A Musicat-only seed and artist radio built
from the eligible library and `my_play_stats`, reusing the mixes' approach behind the existing
radio context. **Licence caution from the report:** the MTG/Essentia pretrained models are
non-commercial (CC BY-NC-SA). **Owner decisions:** replace or keep Liner's My Wave; whether
non-playable external discovery is shown; history retention and training opt-in; commercial
intent.

## 4. Listen Together (later milestone)

**Desktop today:** private Supabase Realtime topics, membership via RPCs, RLS on
`realtime.messages`. The host's player is the truth. The clock is the host's `Date.now()`,
estimated from the 3 lowest-RTT of 12 pings. Guests seek above 0.75 s drift, with no rate
correction. **Native today:** Sonora Session, a server-stamped clock, 250 ms drift threshold,
host can remove members.

**Against the report:** it proposes a server-authoritative timeline with revision and
membership epochs, one authority clock, a ready barrier before play, and topic rotation on
revocation. Desktop has none of these (conflict 9). Supabase caches channel authorization, so
revoking membership in the database does not cut receive access immediately.

**Smallest first milestone:** a disposable harness comparing today's host-broadcast model with
a database-clock probe plus server-published broadcast, on exact Musicat uploads only, measuring
skew and revocation. **Owner decisions still open:** upload-only rooms; host and multi-device
rules; catch-up vs pause-for-all; rate correction vs bit-perfect playback; database clock vs a
dedicated service. (Native's direction is decided; see conflict 10.)

## 5. Contracts that cut across milestones

These are proposals that would touch several features at once, listed so later work does not
invent them twice: a playable-asset descriptor (upload id, asset revision, hash, trim,
duration, a transport grant with expiry); a presentation-clock snapshot; a listen event (event
id, asset, audible duration, origin, termination); a room protocol with epochs; and a
permission generation that scoped caches (vault, IndexedDB, signed links) check. PR #13
defers designing them until a second consumer needs the same contract.

## 6. Owner decisions already recorded (December 7, PR #13)

Summarised from `architecture-reconciliation.md` section 8.1 on PR #13, which is authoritative:
Sonora's actual implementation takes precedence over the research's assumptions; keep the
Symphonia/CPAL engine; YouTube Music search on by default with a disclosure and a persistent
switch; remove Desktop's silent YouTube stand-in; native Listen Together starts from Sonora's
session client on Musicat-controlled infrastructure, and Desktop and native need not share
rooms; PowerSync stays a gate B candidate until its native feasibility is known; the
`lyrics_jobs` fault test on the local stack is approved.
