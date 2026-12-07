# Library search benchmark: methodology

December 7, 2026. A design, written before any engine was run. Nothing here is a result. Results
go in `benchmark-results.md` beside this file, with the date, machine and engine versions of the
run. This is the evidence [ADR 0004](../../decisions/0004-library-search-engine.md) waits for.

## The question

Which engine should answer a search over Musicat's own uploads: the client itself, PostgreSQL,
Meilisearch or Typesense? External providers (YouTube Music and others) are outside this
benchmark. They answer their own searches, and merging them is
[ADR 0005](../../decisions/0005-unified-search-across-providers.md).

## What was measured before designing it

Read-only counts from the production database on December 7, 2026:

| Fact | Value |
|---|---|
| Tracks | 340, all shared |
| Album artists / albums | 128 / 206 |
| Accounts | 4 |
| Tracks with an ISRC | 0 |
| Tracks with non-ASCII metadata | 17 |
| Tracks with CJK metadata | 0 |
| Titles carrying a version word (live, remaster, session, edit, acoustic, version, demo, mix) | 63 |
| Same title and artist on more than one upload | 1 group |
| Size of `tracks` with its indexes | 1480 kB |
| Search extensions installed | none (`pg_trgm`, `unaccent`, `fuzzystrmatch`, `pgroonga` and `rum` are available) |

Read from the code, not run:

- There is no server-side search. Musicat Desktop and the native client both download the whole
  track listing as the signed-in account and match it in memory.
- The native provider (`crates/musicat/src/client.rs`, `search`) keeps a row only when the whole
  query, as one string, sits inside a single field. A query that spans fields, such as
  `george michael careless whisper`, should therefore find nothing. Sonora's own ranking
  (`crates/state/src/search.rs`) scores each term across title, artist and album, but it only
  sees what the provider returned.
- Desktop (`musicatSearch.ts`) requires every word, folds case and accents, and has no typo
  tolerance.
- Access is one rule: `shared or is_owner()` on `public.tracks`.

Two consequences shape the design. The client already holds the whole library, so searching in
the client is a fourth candidate, and it pays no network round trip. And the real library cannot
show how the engines behave at scale, on CJK text or on ISRC lookups, so the benchmark needs
larger and more varied corpora beside it.

## Candidates

| Id | Candidate | Notes |
|---|---|---|
| A | In the client, over the listing it already downloads | A0 is today's native matcher, as the baseline. A1 is a tokenised matcher with accent folding, prefix on the last word and bounded typo tolerance, written for this benchmark. |
| B | PostgreSQL 17 | One `security invoker` function over `pg_trgm`, `unaccent` and a weighted `simple` `tsvector`, with row-level security on. `pgroonga` is tried only if B fails the CJK cases. |
| C | Meilisearch | Self-hosted, default ranking rules first, then a tuned configuration. |
| D | Typesense | Self-hosted, default first, then tuned. |

Every engine is run in its default configuration and in a tuned one, and both are reported, so a
result cannot come from tuning one engine harder than another. Exact versions are pinned and
recorded at run time.

## Corpora

| Tier | Rows | Source | Purpose |
|---|---|---|---|
| T0 | 340 | The real library, exported read-only | What listeners search today |
| T1 | 10,000 | T0 plus public recordings | A large personal library |
| T2 | 100,000 | T0 plus public recordings | The size Polaris and Navidrome target |
| T3 | 1,000,000 | T0 plus public recordings | Stress only; reported, not decisive |

Public rows come from the MusicBrainz core data (CC0): recording title, artist credit, release,
length and ISRC. They are sampled with a fixed seed so that they include other versions of the
same songs, other songs with the same titles, and Japanese, Chinese, Korean, Cyrillic and
accented Latin metadata. The real rows keep their UUIDs in every tier, so the labelled queries
stay valid while the public rows act as distractors. Each tier also marks a fixed 10% of rows
private, since production has no private upload to test against.

## Queries and judgments

About 200 queries, written and labelled before any engine is run and frozen in a file with its
hash recorded. Each names the expected recording or recordings by UUID with a grade from 0 to 3.

| Category | Examples |
|---|---|
| Exact | `george michael careless whisper` |
| Any order | `careless george michael` |
| Prefix, per keystroke | `c`, `co`, `cow`, … `cowboys ang` |
| Typos | `frnak ocean`, `careles wisper`; one and two edits, transpositions, first-letter errors |
| Accents and punctuation | `beyonce`, `asap rocky`, `acdc`, `pink white` |
| Ambiguous | `1999` with and without an artist |
| Versions | album cut against edit; studio against Bedroom Session; live, remaster; two uploads with one title |
| Multilingual | CJK without spaces, romanised against native script, Cyrillic |
| Degenerate | one character, punctuation only, no match, 200 characters |

Typo variants are generated by a seeded script and reviewed by hand. Half of the queries are
used for tuning and the other half only for the reported numbers.

## Measurements

| Dimension | How |
|---|---|
| Relevance | Top-1 accuracy, MRR, NDCG@10 and recall@10, overall and per category, on the held-out half |
| Version discrimination | Share of version queries whose first result is another cut of the song; share where every cut is listed and told apart |
| Typo tolerance, prefix, order, multilingual | The per-category numbers above, plus the zero-result rate |
| Latency | p50, p95 and p99 over at least 2,000 queries per tier, measured twice: inside the engine and end to end from the client process. One client and eight concurrent. Keystroke traces are replayed with the real debounce. |
| Cold and warm | Cold is the first 50 queries after a process restart with the page cache dropped. Warm is after 500 warm-up queries. Candidate A's cold cost is the listing download and index build. |
| Network | Engines are measured on loopback, then the measured round trip from this PC to the production region is added and shown as a separate column. Candidate A has none. |
| CPU and memory | Peak and steady resident memory, CPU seconds for indexing and per 1,000 queries, and index size on disk, sampled from the process |
| Index synchronisation | Time from an insert, a metadata edit, a delete and a change of `shared` in Postgres until search reflects it. Also: the engine down during a write, a restart, a full rebuild, and a drift check after 10,000 random writes. B is transactional by construction and is still measured. |
| Permissions | As a listener, an owner and a signed-out caller: private rows never returned, filter injection through the query, a scoped key reused after access is revoked, time until an unshared track disappears. One leak disqualifies a configuration. |
| Hosting and maintenance | Smallest instance that meets the latency target at T2, the list price on the day with its source, and a count of what each option adds: services, secrets, backups, upgrade steps and failure modes |

## Environment and reproducibility

- One machine for every candidate: Ryzen 7 7800X3D, 31 GB, with the engines on Linux so that
  PostgreSQL, Meilisearch and Typesense share a kernel and a filesystem. Typesense publishes no
  Windows build, and this PC has no Docker and no WSL distribution yet, so installing one is a
  prerequisite. Engines are capped to the CPU and memory of the smallest hosted plan under
  consideration, and also run uncapped.
- The harness lives outside the Cargo workspace, in its own folder, as the lyrics prototype does.
  It never touches production: T0 is exported once, read-only, and every run is against local
  instances.
- One command builds the corpora from a seed, starts each engine, loads it, runs the queries and
  writes raw per-query records. Summaries are computed from those records by a second command.
- Each configuration is run five times. Medians are reported with the spread.
- The real library's metadata and any credentials stay out of the committed files. The committed
  results use counts and query categories, and name only public recordings.

## Decision rule, fixed in advance

1. Any permission leak removes a configuration.
2. Candidates are compared at the tier that matches the library's expected size in two years.
   That number is the owner's to give. Larger tiers are reported as headroom.
3. A candidate that adds a service must earn it: at least 5 points of NDCG@10 over the best
   simpler candidate, or a category the simpler one cannot serve, or the simpler one missing the
   latency target (first library result within 150 ms of the last keystroke, end to end).
4. Within those margins the candidate with fewer moving parts wins.
5. The thresholds in 3 are proposals until the owner confirms them, and they are confirmed before
   the first run.

## Known limits

- One machine and one network path. Hosted engines may behave differently from self-hosted ones.
- Public metadata is cleaner than hand-tagged uploads, so T1 to T3 may flatter every engine.
- The judgments are one person's. Disputed queries are listed with the results.
- Personalisation, popularity and merging with external providers are not measured here.
