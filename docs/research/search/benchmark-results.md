# Library search benchmark: results

Status: **in progress**. No winner is selected. A candidate is proposed only after the default
runs, the tuned runs and the [supplementary validation](validation-plan.md) are complete, and
only with the [limitations](limitations.md) beside it.

Frozen criteria: [methodology](benchmark-methodology.md), [freeze record and amendments](benchmark-freeze.md).
Raw per-query records stay in the local `musicat-search-bench` results folder and are not
committed, because they contain the real library's track ids.

## Environment as run

- Ryzen 7 7800X3D, WSL 2 Ubuntu 24.04, 16 logical CPUs and 15 GiB visible to Linux.
- Candidates are pinned to CPUs 0–7, server clients to CPUs 8–15.
- Versions: PostgreSQL 17.12, Meilisearch 1.60.0, Typesense 30.2, Tantivy 0.27, SQLite (rusqlite
  0.43 bundled) and Rust 1.100.1.
- Harness: `musicat-search-bench` commit `9d0dfe6`.

## Network baseline (measured)

Unauthenticated GETs to the production project's API gateway, answered 401, carrying no data,
from the benchmark PC:

| Sample (UTC) | New connection (DNS + TCP + TLS + request) | Warm p50 | Warm p95 |
|---|---|---|---|
| 2026-12-07 11:24 (60 requests) | 30 + 46 + 38 ms | 17.3 ms | 30.8 ms |
| 2026-12-07 11:25 (200 requests) | 19 + 18 + 23 ms | 12.8 ms | 22.0 ms |

A real search adds PostgREST, the database and the response size to this. One location and one
time of day so far.

## Early results: T1 default configurations (partial, preserved as first seen)

Seen on December 7, about 11:30 UTC, while the runs continued. **Held-out half, T1 (10,300 rows),
default configurations only.** Every figure here may change in meaning once T2/T3, the tuned
configurations and the validation phase exist. They are preserved here, not interpreted.

| Run | NDCG@10 | MRR | top-1 | recall@10 | zero | wrong cut | keys settled | warm p50 ms | warm p95 ms | cold p95 ms | build/open s |
|---|---|---|---|---|---|---|---|---|---|---|---|
| A0 (native today) | 0.297 | 0.308 | 0.303 | 0.300 | 0.682 | 0.000 | 0/21 | 1.56 | 2.13 | 1.59 | 0.01 |
| A0f (native with every-word fix) | 0.774 | 0.783 | 0.743 | 0.801 | 0.161 | 0.128 | 14/21 | 2.10 | 2.64 | 2.23 | 0.01 |
| A0d (Desktop) | 0.802 | 0.817 | 0.795 | 0.820 | 0.144 | 0.021 | 17/21 | 8.17 | 9.67 | 9.15 | 0.01 |
| A1 | 0.917 | 0.927 | 0.895 | 0.949 | 0.005 | 0.000 | 16/21 | 0.23 | 0.75 | 0.82 | 0.06 |
| FTS5 default | 0.747 | 0.764 | 0.733 | 0.758 | 0.186 | 0.191 | 17/21 | 0.02 | 0.11 | 0.15 | 0.05 |
| Tantivy default | 0.721 | 0.703 | 0.619 | 0.827 | 0.054 | 0.160 | 11/21 | 0.05 | 0.16 | 0.33 | 0.23 |
| PostgreSQL default | 0.727 | 0.746 | 0.716 | 0.735 | 0.203 | 0.191 | 16/21 | 1.43 | 1.76 | 1.83 | 0.26 |
| Meilisearch default | 0.923 | 0.915 | 0.883 | 0.950 | 0.034 | 0.170 | 18/21 | 1.03 | 1.50 | 1.85 | 0.61 |
| Typesense default | 0.917 | 0.928 | 0.900 | 0.942 | 0.000 | 0.096 | 17/21 | 0.74 | 2.07 | 1.40 | 0.31 |

Read with these cautions:

- **A1 is compared here with default configurations.** A1 has the shared normaliser and version
  rule built in; the defaults do not. The fair comparison for those couplings (C2, C3 in the
  validation plan) is A1 against the tuned configurations, which do not exist yet.
- **Server latencies are loopback.** The remote target adds the network above.
- **"wrong cut" 0.000 for A0 and A1 means different things.** A0 rarely finds anything at all
  (zero-result rate 0.682).
- Cold-open rows (after a restart and a dropped page cache) have the same relevance and are in
  the raw records. At T1, server start-to-healthy time was not yet recorded. It is from T2.

## How results are reported

Each tier gets four views (freeze amendment 9):

- the main table;
- NDCG@10 and top-1 per category;
- paired bootstrap intervals against the best run in the tier;
- worst-case failure counts by kind.

The failure lists themselves name real tracks and stay local. Only patterns are described here.

This is gate A's evidence ([decision gates](../architecture-review-roadmap.md#decision-gates)). Placement (client
or server) is gate B's question, so results are read per placement: embedded candidates against
the local targets, servers against the remote target.

## Default configurations, all tiers

Pending.

## Tuning (tuning half, T2)

Pending.

## Tuned configurations, all tiers

Pending.

## Change visibility, concurrency, permissions (T2)

Partial, default configurations. Measured December 7, 2026. 30 s per run, harness client pinned
apart from the server (freeze amendment 6).

| Engine | Clients | Result | Queries/s | p50 | p95 | p99 |
|---|---|---|---|---|---|---|
| Meilisearch | 8 | completed | 4,258 | 1.68 ms | 3.36 ms | 4.44 ms |
| Typesense | 1 | completed | 356 | 1.43 ms | 8.51 ms | 28.2 ms |
| Typesense | **8** | **failed: `408 Request Timeout` from the server, about 48 s into the leak and concurrency step; run stopped at the first error** | none | none | none | none |
| Typesense | 32 | completed | 2,490 | 8.96 ms | 33.1 ms | 79.6 ms |

The Typesense failure at 8 clients is a result, recorded as first seen (freeze amendment 10). Its
32-client run, made just after, completed. A rerun with error counting follows the default runs
and will appear as its own row, labelled "rerun", without replacing this one. The other rows are
completed in full when the default runs finish.

## Client-sync payload

Pending.
