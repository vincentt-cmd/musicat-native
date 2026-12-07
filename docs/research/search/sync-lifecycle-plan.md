# Client synchronisation lifecycle and listing pagination: evaluation plan

Status: **planned**, December 7, 2026. This is separate from the frozen search benchmark. It uses
its own database copies and binaries, and changes nothing the frozen runs depend on.

An embedded search design moves the catalogue to every client, and a server design keeps it
behind the network. Comparing only query latency would ignore what each costs the user over the
life of an install. This plan measures that whole life for both shapes, with the same data and
network conditions.

> **Correction and revision, December 7, 2026.** The first version said the native client keeps
> nothing on disk and that the backend has no change cursor or tombstones. Both were wrong. The
> native client persists the whole listing as one JSON value in `cache.sqlite`, keyed by
> provider. `music-app/supabase/schema.sql` has `tracks.updated_at` (trigger, lines 641–647)
> and a 30-day `track_removals` log (lines 657–673), which the legacy Tauri client already uses
> for incremental sync. The designs below are revised after the
> [local-first research](../local-first-sync.md): D-keyset and D-snap are replaced by D-proj
> and D-ps, P5 is dropped, and S0 and S11 are added. See
> [ADR 0008](../../decisions/0008-catalogue-sync-and-local-cache.md) for the risks found in
> the existing cursor.

## 1. Designs compared

| ID | Shape | How a client gets and keeps data |
|---|---|---|
| D-now | Today's native client | PostgREST listing, `order=id.asc&offset=N&limit=1000` until a short page, stored as one JSON value in `cache.sqlite`, re-downloaded in full on refresh |
| D-proj | Purpose-built SQLite projection | Typed tables in the client's SQLite, a commit-ordered cursor, the existing `track_removals` tombstones, FTS5 updated in the same transaction as the rows |
| D-ps | PowerSync, self-hosted | The PowerSync service reads Postgres's write-ahead log; the client holds a SQLite replica filled by buckets with checkpoints. Runs only if S0 passes |
| D-server | Server search | No catalogue download. Every search is a request: PostgreSQL, or a search service behind the backend |

Today's `updated_at` is stamped with `now()`, the transaction's start time. It is therefore not
a safe cursor on its own (the late-commit trap). D-proj needs a commit-ordered cursor, for example
a sequence assigned at commit or a change table. That exists only in the local copies
(`msb_sync_t2`, `msb_sync_t3`), so this plan's schema is a proposal, not a migration.

## 2. Environment

- WSL Ubuntu 24.04, the same machine and core pinning as the frozen benchmark.
- PostgreSQL 17.12 with the production row-level-security shape (`shared or is_owner()`), plus
  PostgREST at a pinned version in front of it, serving the copies. The listing then goes
  through the same HTTP and JSON layer as production.
- A client simulator: a new binary in `musicat-search-bench`. It reuses the Musicat client's
  request shapes and the A1/FTS5/Tantivy builders, plus an on-disk cache (bitcode snapshot or
  SQLite file).
- **Network shaping** with `tc netem` on a dedicated veth pair, never on loopback during frozen
  runs:

  | Profile | RTT | Bandwidth | Loss |
  |---|---|---|---|
  | Measured | 15 ms | 100 Mbit/s | 0 |
  | Home Wi-Fi | 40 ms | 50 Mbit/s | 0.1% |
  | Mobile | 120 ms | 10 Mbit/s | 1% |

  The measured profile comes from gateway timings to the production project (unauthenticated,
  no data). Those are already recorded in `results/raw/gateway_rtt.jsonl` in the bench repo.

## 3. Lifecycle scenarios

Each runs at T1, T2 and T3, for each design and network profile, five times.

| # | Scenario | Measured |
|---|---|---|
| S0 | PowerSync packaging check (D-ps only, before anything else) | Whether a client can ship inside the native Windows release without a JavaScript runtime; the licence at a pinned commit. If either fails, D-ps is documented and dropped |
| S1 | First install: empty cache to first usable search | Wall time, bytes down/up, requests, server CPU and DB time, client CPU and peak memory |
| S2 | Persisting the cache | Write time, size on disk, crash safety (kill mid-write, then restart) |
| S3 | Warm start: app restart with a cache | Time to first search result, to first *fresh* result after checking for changes, memory |
| S4 | Incremental sync after 0, 10, 1,000 and 10,000 changes | Bytes, requests, time until the changes are searchable |
| S5 | Metadata edit by the owner | Time until another listener's client shows it (poll interval vs a realtime channel), bytes per edit |
| S6 | Deletion | Time until the row disappears from listeners' search; whether anything stale stays playable |
| S7 | Permission revocation (row unshared; listener removed from a share) | Time until it disappears from search. For embedded designs, also what stays on the listener's disk: a client cache cannot be clawed back, so revoked metadata stays readable offline until the next sync. That is a property of the design, recorded as such. Also: the cache is purged or partitioned when a different account signs in on the same machine |
| S8 | A day of normal use (a churn model: 0.5% of rows edited, 0.1% deleted, 0.2% added per day; 200 searches per active listener) | Total bytes and requests per listener per day; server cost per 1,000 listeners |
| S9 | Long offline, then reconnect (30 days of churn) | Delta vs full re-download, whichever the design picks, and the time it takes |
| S10 | Concurrent first installs (10, 100 clients at once) | Server p95 per page, total time, errors |
| S11 | Correctness oracle, with injected faults: a transaction that commits behind a client's cursor; the client killed in the middle of applying a page; a row unshared during the first download | After each fault and one more sync, the client's set equals the server's visible set exactly. Any missing or extra row is a failure, not a latency |

D-server has no S1–S4 download. Its cost is paid per search (S8) and as round trips per keystroke,
which come from the frozen benchmark's remote numbers plus the network profile.

## 4. Pagination: is OFFSET a bottleneck at T2 and T3?

Today's listing pages with OFFSET. PostgreSQL must walk and discard every earlier row. Under
row-level security it must also check the policy for each, so a full listing costs about n²/2000
row visits: about 5 million at T2 and about 500 million at T3. The requests are sequential, so
round trips add up too: 100 at T2 and 1,000 at T3.

Measured on the local stack, not production:

| Variant | What |
|---|---|
| P1 OFFSET, 1,000 per page (today) | Per-page latency against offset; total time; `EXPLAIN (ANALYZE, BUFFERS)` at offsets 0, 50k, 500k, 990k |
| P2 Keyset, 1,000 per page | `id > last` on the primary key index |
| P3 Keyset, 10,000 per page | Fewer round trips, bigger responses |
| P4 Parallel ranges | The id space split into k ranges fetched at once (k = 4, 8) |
| P6 RPC stream | One PostgreSQL function returning the visible set as one compressed response |

Each variant is run under all three network profiles, at T2 and T3, with 1 and 10 concurrent
clients. It reports total time, server DB time, bytes and peak memory. The frozen benchmark's
`sync_payload` measurement (bytes for D-now) feeds into this but is not changed by it.

## 5. Decision inputs this produces

For each design, per tier and network profile: time to first search on a new install, warm start
time, daily bytes and requests per listener, change, delete and revoke visibility times, and
server cost per 1,000 listeners. Together with the frozen search results and the validation
phase, these let the choice rest on the whole user experience, not query latency alone. The
frozen client-sync gate (25 MB compressed, 2 s build at T2) stays as frozen. The lifecycle
numbers are reported beside it, not instead of it.

## 6. Scope: what runs first

This plan serves gate B ([0008](../../decisions/0008-catalogue-sync-and-local-cache.md)) and
does not wait for gate A's engine choice. The embedded index builders are taken from the frozen
benchmark as they are.

**Must-have** (could change the decision):

- S0 first;
- pagination P1 and P2 at T2 and T3, with 1 client;
- S1, S3, S4 (0 and 1,000 changes), S7, S8 and S11, for D-now, D-proj, D-ps (if S0 passes)
  and D-server, at T2 on the measured and mobile profiles.

(P5 was dropped on December 7: a snapshot file is an optimisation of the first download that
either D-proj or D-ps could add later, not a separate design.)

**Only if a must-have result is close to a threshold or to another design**:

- S2, S9 and S10;
- P3, P4 and P6;
- the home Wi-Fi profile;
- T1, and T3 for lifecycle scenarios;
- 10 concurrent clients.

## 7. Limits

- Synthetic churn. Real upload, edit and share patterns are unknown at this scale.
- One server machine. A managed Supabase instance and edge network behave differently.
- `tc netem` models delay, bandwidth and loss, not real Wi-Fi or mobile radio behaviour.
- Realtime delivery (Supabase Realtime) is not run locally. S5 records poll-based visibility and
  states the realtime alternative as an assumption.
