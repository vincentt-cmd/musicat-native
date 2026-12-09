# 0008. What clients hold locally, and how it stays in sync

Status: Proposed. Gate B of the [decision gates](../research/architecture-review-roadmap.md#decision-gates). Recorded
December 7, 2026.

## Context

Read from code (corrected December 7, 2026; see the correction note below):

- The native client pages the whole listener-visible listing with
  `order=id.asc&offset=N&limit=1000` until a short page (`crates/musicat/src/client.rs`,
  `listing`). The catalogue feeds Sonora's library, which stores the whole track list as one JSON
  value in `cache.sqlite` (`crates/state/src/library.rs`, `keep`, and `snapshot.rs`). It is
  restored at launch and dropped on sign-out. It is keyed by provider, not by account, and has no
  cursor and no search index. Each refresh downloads everything again.
- Desktop downloads the listing and keeps it in memory only.
- The backend schema (`music-app/supabase/schema.sql`) already has a change cursor and
  tombstones: `tracks.updated_at`, maintained by a trigger (lines 641–647), and a
  `track_removals` log of deletes and unshares kept for 30 days (lines 657–673). Whether
  production has both applied is not confirmed.
- The legacy Tauri client already syncs incrementally with them (`src/lib/cloud.ts`, lines
  99–186). It uses a 2-minute overlap on the cursor and a full reload every week.

Three risks in the existing design, read from code:

- **The late-commit trap.** The trigger stamps `now()`, which is the transaction's start time,
  not its commit time. A long transaction can commit with a stamp behind a client's cursor, and
  that client never sees the change. The overlap hides most cases; the weekly reload is the
  backstop.
- **Enrichment churn.** Lyrics checks, tags and genres also bump `updated_at`, so incremental
  syncs carry rows whose listing columns did not change.
- **A privacy leak.** `track_removals` is readable by every signed-in user (`using (true)`, line
  664). Any listener can read the ids, not the titles, of tracks another owner made private. The
  fix belongs in a reviewed migration; the evaluation does not change production.

> **Correction, December 7, 2026.** The first version of this record said the native client
> "keeps nothing on disk" and that "there is no change cursor and no tombstone". Both were
> wrong: the listing is persisted in `cache.sqlite`, and the schema has `updated_at` and
> `track_removals`. The local-first research review found the errors. The
> [sync plan](../research/search/sync-lifecycle-plan.md) is corrected the same way.

Musicat is planned as a streaming platform (100k as the primary design target, 1M as stress).
At that size, whether a client holds the catalogue is an architectural question of its own,
separate from which search engine ranks it (gate A, [0004](0004-library-search-engine.md)).

## Options

| Option | For | Against |
|---|---|---|
| A. Full catalogue on every client, synced incrementally | Instant, offline search; no per-keystroke server cost | Download and storage grow with the catalogue; a change feed and tombstones are needed; revoked metadata stays on the client until it syncs |
| B. Per-user subset on the client (likes, playlists, offline, recent), catalogue searched on the server | Small sync; offline for what the user owns; catalogue scale handled server-side | Two search paths to merge; network needed for catalogue search |
| C. Nothing cached; every search on the server | One source of truth; revocation immediate | A round trip per keystroke; no offline search |

## Research input, December 7, 2026 (proposals, not decisions)

[local-first-sync.md](../research/local-first-sync.md) and the
[synthesis](../research/architecture-synthesis.md) recommend option A or B with an embedded
SQLite projection. They name PowerSync as the leading off-the-shelf engine. The owner's
instruction is to **compare PowerSync with a purpose-built SQLite projection** rather than assume
a custom protocol is better. Neither is approved.

| Candidate | What it is | What must be checked first |
|---|---|---|
| D-ps: PowerSync | Self-hosted service reading Postgres's write-ahead log; clients hold a SQLite replica filled by buckets with checkpoints | Packaging (S0): can it ship inside the native Windows release without a JavaScript runtime? The Rust client was not confirmed. Licence: the report says Apache-2.0; verify at a pinned commit, since parts may use a source-available licence. Buckets do not inherit row-level security, so visibility rules are written twice. |
| D-proj: purpose-built projection | Typed tables in Sonora's existing SQLite, a commit-ordered cursor, the existing `track_removals` tombstones, and FTS5 updated in the same transaction | A commit-ordered cursor needs a schema change (for example a sequence assigned at commit, or a change table), proposed by migration only. The revocation purge and crash recovery must be written and tested. |

Both are kept alongside D-now (today's design, re-baselined after the correction above) and
D-server (option C). The same fixture and the same correctness oracle apply to all of them. The
oracle injects three faults: a late commit behind the cursor, a crash in the middle of applying a
page, and an unshare during the first download.

Conflicts between the research and the code:

- The research assumes no persisted cache. Native already has one, and it is keyed by provider,
  not by account. Account switching must purge or partition it.
- The research's "monotonic cursor" assumption does not hold for today's `updated_at`.
- Tombstones exist, but the `track_removals` read policy leaks ids (above).

## What is assumed, not known

- The size of a full sync at 100k and 1M rows, compressed, and whether it is acceptable on a
  first install.
- Whether OFFSET pagination is a practical bottleneck at those sizes. By arithmetic it is
  quadratic in the number of rows visited under row-level security, but that is not yet measured.
- Real edit, delete and share churn.

## How it will be decided

By the [sync lifecycle and pagination evaluation](../research/search/sync-lifecycle-plan.md),
must-have items only, unless results are close:

- S0, the PowerSync packaging check, first. If it fails, D-ps is documented and dropped.
- listing variants P1 (OFFSET) and P2 (keyset) at T2 and T3;
- scenarios S1 (install), S3 (warm start), S4 (incremental), S7 (revocation, including the
  purge on account switch), S8 (daily bytes) and S11 (the correctness oracle) at T2, on the
  measured and mobile network profiles, for D-now, D-proj, D-ps (if S0 passes) and D-server.

The frozen benchmark's client-sync gate (25 MB compressed, 2 s build at T2) is one input.

## Constraints on any outcome

- A listener never sees a private upload. Revocation's worst-case delay is stated explicitly.
- Upload ids are stable and play the exact recording ([0002](0002-r2-media-and-exact-recording-playback.md)).
- Postgres remains authoritative ([0001](0001-supabase-postgres-system-of-record.md)). Any change
  feed is derived from it.
- Production schema changes (change cursor, tombstones) are proposed through a reviewed
  migration, never applied by the evaluation.
