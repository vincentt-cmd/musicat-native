# Sonora Sessions as Musicat's Listen Together

December 7, 2026. A code review, not a decision. Nothing was built, run or deployed. The owner
named self-hosting or adapting this server the leading candidate for native Listen Together
([reconciliation 8.1](../architecture-reconciliation.md#81-decisions)).

Sources read in full:

- Server: `sonorahq/sonora-sessions` at `771522ca` (November 22, 2026), about 1,100 lines of Rust
  in `src/` (`main.rs`, `hub.rs`, `socket.rs`, `protocol.rs`, `proxy.rs`), its `Cargo.toml`,
  `Cargo.lock`, `Dockerfile`, `README.md` and `COPYING`.
- Client: `crates/state/src/listening/` on `musicat-release-safety` (#11): `mod.rs`, `link.rs`,
  `wire.rs`, `server.rs`, about 1,500 lines. Also `crates/musicat/src/client.rs` for how a member
  reads a shared track.

Labels: **read from code** (with a file), **reported** (a README's own claim), **proposal**,
**open**.

## Verdict

Adapting it is feasible and small. Using it as is would not meet Musicat's rules. The client is
the valuable part and fits Musicat already: it shares track ids, never media URLs or private
covers, and every member plays through their own account. The server has **no authentication**,
lets **any member** change what plays, keeps everything in memory in one process, and corrects
drift only by seeking, against a position that ignores output latency. Each gap has a bounded
fix (section 11). The owner's decisions and release requirements are in section 13. None needs a new protocol or a rewrite.

## 1. Licence and dependencies

- Read from code: the server is `AGPL-3.0-or-later` (`Cargo.toml`, `COPYING`). The native client
  is GPL-3.0-or-later. GPLv3 and AGPLv3 each allow combining with the other (section 13 of each).
- What it asks of Musicat, as read from the licence text (not legal advice): running a
  **modified** server for users over a network obliges Musicat to offer those users that
  version's complete source (AGPLv3 section 13), for example a link the client or the server
  shows. Code compiled into the server, such as an authentication module, falls under the AGPL
  with it. Separate programs that talk to it over the network, such as Supabase or the `media`
  function, do not. Distributing a server binary carries the usual GPL source duties.
- Dependencies, from `Cargo.lock` at `771522ca`: 94 crates, each looked up at its exact version
  in crates.io's registry metadata (December 7). **All 94 are permissive or offer a permissive
  choice:** `MIT OR Apache-2.0` 50, `MIT` 28, `Apache-2.0 OR MIT` and `MIT/Apache-2.0` 4,
  `Unlicense OR MIT` 2 (`aho-corasick`, `memchr`), `BSD-2-Clause OR Apache-2.0 OR MIT` 2
  (`zerocopy`, `zerocopy-derive`), `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` 3 (`wasi`,
  `wasip2`, `wit-bindgen`, WebAssembly targets only), `MIT AND BSD-3-Clause` 1 (`matchit`),
  `MIT OR Apache-2.0 OR LGPL-2.1-or-later` 1 (`r-efi`, UEFI targets only; MIT or Apache is taken),
  `Apache-2.0 OR BSL-1.0` 1 (`ryu`), `Apache-2.0` 1 (`sync_wrapper`), and
  `(MIT OR Apache-2.0) AND Unicode-3.0` 1 (`unicode-ident`). Apache-2.0 may be combined into an
  AGPLv3 work. **The licence review is complete at the level of each crate's declared licence.**
  Two things it does not cover: each crate's LICENSE file was not opened, and security
  advisories were not checked. A `cargo deny check` (licences and advisories) on the pinned commit
  goes with the local prototype after the benchmark.
- What a Musicat release would carry: the modified server's source offered to its users (a link
  from the server's `/` and from the client's Sessions settings), the upstream copyright and
  licence notices kept, and Musicat's own changes under AGPL-3.0-or-later.

## 2. Protocol

Read from code (`protocol.rs`, `wire.rs`): JSON over WebSocket text frames, version 1. Both sides
keep their own copy of the types, so new fields must be optional.

| Client sends | Server sends |
|---|---|
| `create` (version, name, image, provider) | `joined` (code, provider, your id, members, latest state, server clock) |
| `join` (version, code, name, image, providers held) | `members` |
| `state` (playback, own sequence number) | `state` (playback, by whom, their sequence) |
| `leave`, `kick` (host only), `ping` (client clock) | `pong` (echo, server clock), `ended`, `kicked`, `error` (reason) |

A shared playback is the current track, up to 100 upcoming tracks, which of them were queued by
hand, playing or paused, a position in milliseconds and the server's clock when it arrived
(`at`, always overwritten by the server). The server reads nothing from a track but its `id`,
which it uses to drop `local:` files.

Limits (read from code, `hub.rs`, `socket.rs`, `main.rs`): 16 members per session, 10,000
sessions, 3 live sessions started per address, 32 connections per address, 20 wrong codes per
address per 10 minutes, 512 KiB per message, 64 queued replies per connection, 60 s of silence
before hang-up. An IPv6 address counts by its /64.

## 3. Authentication

Read from code: **there is none.**

- The six-digit code is the only credential, about one million values. Guessing is limited per
  address only, so many addresses can enumerate codes.
- Names and pictures are whatever the client says. A picture must be an https URL under 2 KiB,
  and every member's client loads it, which tells that host each member's address.
- `providers` in `join` is the client's own claim, checked only against the session's provider
  slug.
- Kicking removes a member, who can rejoin at once with the same code.

That fits Sonora, where a session carries only public catalogue ids. For Musicat it does not:
track names of private uploads would be readable by anyone holding or guessing a code.

## 4. Supabase Auth integration (proposal)

Feasible without touching the protocol's shape:

1. The client sends the account's Supabase access token when it connects. `tokio-tungstenite`
   can set an `Authorization` header on the upgrade request, or the token can ride in `create`
   and `join` as an optional field.
2. The server verifies the token itself: signature against the project's published signing keys,
   expiry, issuer and audience. **Open:** whether this project signs with asymmetric keys, which
   allows local verification, or with the legacy shared secret, which would need the secret on
   the session server. Check before building.
3. The member's id becomes the account's user id, and the display name comes from the token or
   profile, not from the client.
4. The token expires (about an hour by default). The client sends its refreshed token before
   then. The server disconnects a member whose token lapses. Token expiry and account re-checks
   are a backstop for an account that loses access to Musicat. They are **not** how a member is
   removed from a room: removal takes effect at once (section 13, corrected).
5. Who may join: an authenticated Musicat account holding the code, which is an invitation, not
   authentication (owner decision, section 13). A removed account stays barred for the session's
   life.

The AGPL applies to this module (section 1).

## 5. Exact-recording identity

Read from code: what plays is the shared track's provider-scoped id. Each member starts that id
(`apply` in `mod.rs`); for Musicat that is the upload UUID behind `musicat://track/<uuid>`. Nothing
matches by title, ISRC or duration, and nothing substitutes another recording. **This already
meets record 0002.**

Gap: what a member sees comes partly from the sender. `outgoing()` sends id, name, artists,
artist links, album, album artist, album id, duration, explicit and ISRC, and the cover only when
the provider's art is public. Musicat's is not (`MusicProvider::public_art` defaults to false),
so no signed cover URL ever leaves the client.

## 6. Per-listener media authorization

Read from code: no media bytes, URLs or credentials pass through the session. Each member reads
each shared track with their own account (`read_own` → `tracks_by_id` → for Musicat, the listing
or a `tracks` read under the member's token, so row-level security applies), and plays it through
their own provider, which for Musicat means the `media` function authorizes that upload for that
account. **Authorization per listener holds by construction.**

Gaps:

- A member who may not read a track keeps the sender's copy of its metadata (`with_own` falls
  back to it). So a private upload's title and artist reach members who cannot play it, and
  reach the server's operator. **Open:** what the player shows when `media` then refuses. Not
  traced.
- Proposal: for Musicat, send only the id and duration. Members already read their own copy for
  display, so nothing visible is lost, and the server never holds a title. The change is in
  `outgoing()`, a few lines.

## 7. Clock synchronization and drift correction

Read from code (`link.rs`, `mod.rs`):

- The client's clock is monotonic from launch, so a system clock change never moves it. The
  server's is wall clock (`SystemTime`).
- 10 pings 150 ms apart on connect, then one every 5 s. Each gives a round trip and an offset
  (`server + rtt/2 − here`). The last 8 are kept. The one with the shortest round trip is
  trusted. This assumes the path is symmetric.
- Where the session should be now: `position + (server now − at)` while playing, clamped to the
  track's length.
- Every 2 s, and after a load, the client compares `Playback::live_position()` with that. Beyond
  250 ms apart it seeks. Beyond 80 ms when the session just paused, resumed or loaded a track.
  There is no rate correction. A seek may be audible.
- A track near its end (within 5 s) is allowed to finish rather than be cut when the session moves
  on, for at most 5 s.

What this means for Musicat: `live_position()` is the engine's **consumed-sample position**: samples
handed to the output, not samples heard
([reconciliation 8.3](../architecture-reconciliation.md#83-findings-what-the-reported-position-means)).
Two members on different outputs, say wired and Bluetooth, can each be "in step" by this measure
and still hear the song apart by the difference in their output latency. The size of that
difference is unmeasured. The 250 ms tolerance may hide it or may not. The measurement plan is in
reconciliation section 8.6. No fixed correction is assumed.

## 8. Shared queue

Read from code:

- The shared state is a whole snapshot: the current track and up to 100 upcoming (the hand-queued
  ones, then the next 20 of the collection). Any member's change publishes a new snapshot.
- The server orders snapshots by arrival and echoes each to everyone, sender included. A client
  ignores another member's snapshot while one of its own is still unechoed (`seq`). So a client
  never jumps back to an older state, but two members editing at once resolves as last writer
  wins, and the earlier edit is lost.
- Following a session turns shuffle off locally.
- The host's only privileges are kicking and ending the session by leaving on purpose. Anyone
  can skip, seek, pause or reorder.

## 9. Reconnection and state recovery

Read from code:

- Client: on a dropped link it retries 8 times, waiting 1, 2, 4, 8, 16, 16, 16 and 16 s (about
  80 s in all), each time rejoining by code. Then it gives up with a toast.
- Server: a session outlives its last member by 120 s. A rejoin gets a new member id and the
  latest snapshot in `joined`, and the client catches up from it. A host who drops hands hosting
  to the next member, or to whoever returns first to an empty session. A former host who
  returns is no longer host.
- The server keeps nothing on disk. A restart ends every session.
- A client too slow to read (64 queued replies) loses messages, and they are not sent again.
  That client stays out of step until the next snapshot arrives. There is no periodic resend
  and no gap detection.
- On sign-out, or a switch to another provider, the client leaves the session.

## 10. Deployment and resources

Reported (README, Dockerfile) and read from code:

- One Rust binary. The Docker image builds on `rust:1-bookworm` and runs on distroless as non-root,
  on port 8080, with `/health` and a built-in health check. It needs a TLS reverse proxy that
  allows WebSocket upgrades.
- `TRUSTED_PROXIES` defaults to Cloudflare's ranges. Behind any other proxy it must be set, or
  every client counts as the proxy's address against the per-address limits.
- Reported: about 9 KiB per idle connection. The image's default allows 100,000 connections in
  about 1 GB. Not measured here.
- One process with one lock and no shared state: one instance only. Several instances would need
  sticky routing by code and a shared store.
- For Musicat's tens of listeners, the smallest container or VM a provider offers would very likely
  do. That is an estimate. Running it is new infrastructure and needs the owner's approval. Nothing
  is deployed by this review.

## 11. What Musicat would change (proposal, in order)

| # | Change | Where | Size |
|---|---|---|---|
| 1 | Verify a Supabase token on connect and on refresh; identity from the token | Server, new module | M |
| 2 | Send only id and duration for Musicat tracks | Client `outgoing()` | S |
| 3 | Room policy: who may join, kicked user ids barred for the session | Server `hub.rs` | S |
| 4 | Control policy as decided (section 13): host controls by default, host may share controls, members may add to the queue | Server `hub.rs`, client | M |
| 5 | Resend the latest snapshot periodically, or on a sequence gap | Server or client | S |
| 6 | A source link for the modified server (AGPL section 13) | Server `/` route | S |
| 7 | An output-latency correction, only if the measurement shows one is needed | Client, engine | M |

Not needed: compatibility with Desktop's Realtime rooms (owner decision 3), persistence (sessions
are short and a restart is rare), several instances, or a new wire format. Desktop keeps its
rooms unchanged during the transition.

## 12. Open questions

- Whether the project's tokens can be verified locally (section 4).
- What the player shows when a member's `media` request is refused (section 6).
- The output-latency difference between members' devices (section 7).

## 13. Owner decisions, December 7, and what they require

The owner approved these for Musicat's Listen Together:

| Decision | What it means for the adapted server and client |
|---|---|
| Host-controlled playback by default | Only the host's `state` changes what plays. Other members' playback states are refused unless shared controls are on |
| The host may turn on shared playback controls | A room setting, held by the server, changed only by the host, announced to members |
| Members may add tracks to the queue | A new `queue_add` request, separate from `state`, so adding a track never needs control of playback. Applied by the server against the current revision |
| Moderation, ownership transfer and member removal stay with the host | `kick`, a new `transfer`, and the shared-controls setting are host-only. A removed account is barred for the session's life. A host who drops still hands over as today, unless the owner decides otherwise later |
| Authenticated Musicat accounts only. The room code is an invitation, not authentication | Section 4: a Supabase token checked on connect and on refresh. The code finds the room. The token decides who you are. A connection without a valid token is refused |
| Sonora Sessions stays the leading candidate | Adapt, do not replace |
| A local prototype after the benchmark, never publicly hosted | Runs on this PC against the local real stack only. No public address, no deployment |
| Licence review completed | Section 1 |

Required before any release, each with the change that answers it:

| Requirement | Change |
|---|---|
| Authentication | Token verification on connect and on refresh; identity and display name from the account (section 4) |
| Roles | Host, member; host-only controls as above; shared controls as a host setting |
| Private metadata leakage | Musicat tracks shared as id and duration only (section 6); pictures only from Musicat's own profile data, not arbitrary URLs |
| Revisioned state | A room revision number that the server increments on every accepted change and sends with every state. Clients apply only newer revisions. A request carries the revision it was based on |
| Concurrent queue edits | Queue changes as operations (`queue_add`, and host or shared-control `queue_move`/`queue_remove`) applied in order by the server, instead of whole-snapshot last-writer-wins |
| Missed messages | A client that sees a revision gap asks for a snapshot, and the server sends the full state periodically while a room is active |
| Membership revocation | **Corrected by the owner, December 7:** removing a member immediately (1) revokes their membership in the server's room state, (2) closes their room connection after sending `kicked`, and (3) rejects any further command from that connection or that account for the room, including a rejoin with the code, for the room's life. Today's server does only part of this: `kick` removes the seat and sends `kicked` but leaves the socket open, ignores later `state` requests silently, and lets the member rejoin at once with the code (read from code, `hub.rs` `kick`, `share`; `socket.rs`). Token expiry and account re-checks on refresh remain, as a separate backstop for an account that loses access to Musicat, never as the removal mechanism |

Messages in this table are proposals for the prototype, not a frozen protocol.
