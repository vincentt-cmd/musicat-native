# 0008. What clients hold locally, and how it stays in sync

Status: Proposed. Gate B of the [decision gates](../ROADMAP.md#decision-gates). Recorded
December 7, 2026.

## Context

Read from code: both clients download the whole listener-visible listing and keep it in memory.
The native client pages it with `order=id.asc&offset=N&limit=1000` until a short page
(`crates/musicat/src/client.rs`, `listing`). It holds the listing for an age limit and keeps
nothing on disk. There is no change cursor and no tombstone, so the only way to see an edit,
delete or unshare is to download everything again.

Musicat is planned as a streaming platform (100k as the primary design target, 1M as stress).
At that size, whether a client holds the catalogue is an architectural question of its own,
separate from which search engine ranks it (gate A, [0004](0004-library-search-engine.md)).

## Options

| Option | For | Against |
|---|---|---|
| A. Full catalogue on every client, synced incrementally | Instant, offline search; no per-keystroke server cost | Download and storage grow with the catalogue; a change feed and tombstones are needed; revoked metadata stays on the client until it syncs |
| B. Per-user subset on the client (likes, playlists, offline, recent), catalogue searched on the server | Small sync; offline for what the user owns; catalogue scale handled server-side | Two search paths to merge; network needed for catalogue search |
| C. Nothing cached; every search on the server | One source of truth; revocation immediate | A round trip per keystroke; no offline search |

## What is assumed, not known

- The size of a full sync at 100k and 1M rows, compressed, and whether it is acceptable on a
  first install.
- Whether OFFSET pagination is a practical bottleneck at those sizes. By arithmetic it is
  quadratic in the number of rows visited under row-level security, but that is not yet measured.
- Real edit, delete and share churn.

## How it will be decided

By the [sync lifecycle and pagination evaluation](../research/search/sync-lifecycle-plan.md),
must-have items only, unless results are close:

- listing variants P1 (OFFSET), P2 (keyset) and P5 (snapshot plus delta) at T2 and T3;
- scenarios S1 (install), S3 (warm start), S4 (incremental), S7 (revocation) and S8 (daily
  bytes) at T2, on the measured and mobile network profiles.

The frozen benchmark's client-sync gate (25 MB compressed, 2 s build at T2) is one input.

## Constraints on any outcome

- A listener never sees a private upload. Revocation's worst-case delay is stated explicitly.
- Upload ids are stable and play the exact recording ([0002](0002-r2-media-and-exact-recording-playback.md)).
- Postgres remains authoritative ([0001](0001-supabase-postgres-system-of-record.md)). Any change
  feed is derived from it.
- Production schema changes (change cursor, tombstones) are proposed through a reviewed
  migration, never applied by the evaluation.
