# Library search benchmark: methodology

Version 2, December 7, 2026. Supersedes version 1 of the same day. This file describes the
design and is frozen before any candidate runs. Results go in `benchmark-results.md` beside it,
with the date, machine and versions of each run. The freeze is recorded in `benchmark-freeze.md`,
which carries the hashes of the corpora, queries, labels and this specification. This is the
evidence [ADR 0004](../../decisions/0004-library-search-engine.md) waits for.

## The question

Which architecture should answer a search over Musicat's own catalogue? The candidates are
embedded search in the client, PostgreSQL, or a dedicated search service. External providers
such as YouTube Music answer their own searches. Merging their results is
[ADR 0005](../../decisions/0005-unified-search-across-providers.md), measured separately.

## Scale: what the benchmark designs for

Musicat is meant to become a full music streaming platform, not a personal library manager. The
production library on December 7, 2026 (340 tracks, 4 accounts) is an early-development
snapshot. It is the real-world baseline for metadata quality, not the design target.

| Tier | Tracks | Role |
|---|---|---|
| T0 | 340 | Real production metadata. Checks behaviour on real, hand-tagged data. |
| T1 | 10,000 | Near-term growth. |
| T2 | 100,000 | **Primary design target.** The decision is made here. |
| T3 | 1,000,000 | Long-term stress test. Reported as headroom; a candidate may fail it without being excluded. |

Beyond catalogue size, the decision also weighs:

- **Several users at once.** A server-side engine serves every user, so throughput and tail
  latency under concurrency matter. An embedded engine runs on each user's device, so
  per-device cost matters instead: the download, index build, memory and storage of the
  catalogue on every client.
- **Continuous ingestion.** Uploads and metadata edits arrive all the time. The benchmark
  measures how quickly each candidate reflects them and what they cost while queries run.
- **Large external catalogues.** These stay at their providers and are searched there. Musicat
  does not index YouTube Music.
- **Network use.** Per keystroke for server-side search; per sync for embedded search.
- **Extensibility.** Other entity types (albums, artists, playlists), facets, and an ISRC or
  other identifier lookup. These are recorded as capabilities, not scored.

The benchmark does not favour the current small catalogue, and it does not reward complexity
added only for hypothetical growth. Every cost is measured at every tier, so a reader can see
where an architecture stops being adequate.

## What was established before designing it

From production, read only, on December 7, 2026: 340 tracks, all shared, 132 distinct artist
strings, 206 albums, no ISRC, no CJK, 17 tracks with non-ASCII metadata, 63 version-marked
titles, 3 titles shared by more than one upload. No search extension is installed. `pg_trgm`,
`unaccent`, `fuzzystrmatch`, `pgroonga` and `rum` are available.

From code:

- No server-side search exists. Both clients download the account's listing (`order=id.asc`,
  1,000 rows a page) and match it in memory.
- **The native multi-field bug is reproduced.** The Musicat provider keeps a row only when
  the whole query, as one string, sits inside one field. A test against the real `Row::mentions`
  at `f1bf42a4` gave:

  | Query | Found |
  |---|---|
  | `careless whisper`, `george michael`, `careless` | yes |
  | `george michael careless whisper`, `careless whisper george michael` | no |
  | `careless george michael`, `whisper careless` | no |
  | `careles wisper` | no |

  Sonora's ranking in `state::Search` scores terms across fields, but it only ranks what the
  provider returned.
- Polaris, studied in its source at `1d096e09`, has no typo tolerance, no relevance ranking and
  no accent folding. It finds case-insensitive substrings through bigram posting lists, sorts
  results by artist, year and album, and rebuilds its whole index on every change. What is worth
  borrowing is its data layout: interned strings, value-level postings, and scanning the rarest
  n-gram first. Its matching is not worth borrowing.

## Candidates

| Id | Candidate | Where it runs |
|---|---|---|
| A0 | Today's native matcher: `Row::mentions` filter, then Sonora's `fit` and `placed` ordering, copied verbatim | In the client |
| A0d | Today's Desktop matcher (`musicatSearch.ts`): every word, accent folding, title weighted | In the client |
| A1 | Improved native matcher, written for this benchmark (below) | In the client |
| E1 | Tantivy | Embedded, in the client |
| E2 | SQLite FTS5 | Embedded, in the client |
| P | PostgreSQL 17 with `pg_trgm` and `unaccent`, row-level security on | Server |
| M | Meilisearch | Server |
| S | Typesense | Server |

A hosted engine is not assumed to beat an embedded one, and the reverse is not assumed either.

### A1, the improved native matcher

A1 is specified before any run so that its design cannot follow the test results.

- **Normalisation:** NFKD, combining marks removed, lowercase. Apostrophes are dropped. `$` and
  `!` between letters become `s` and `i`. Other punctuation separates tokens, and the joined
  form is indexed too (`ac/dc` gives `ac`, `dc` and `acdc`).
- **Index:** interned field values, a sorted token dictionary held in an FST, and postings from
  token to value to track, using `u32` ids throughout.
- **Matching:** every query word must match some field. The last word also matches as a prefix.
  Typos follow Meilisearch's default budget: none up to 4 characters, 1 edit for 5 to 8, 2 for 9
  and more, with transpositions counted as one edit. When nothing matches, words are dropped
  from the end until something does.
- **Ranking, as ordered criteria in Meilisearch's style:**
  1. words matched;
  2. fewer typos;
  3. a field match for the whole query, or words in their query order;
  4. field importance: title, then artist, album artist, album;
  5. exact word over prefix;
  6. a plain cut over a version-marked cut when the query names no version;
  7. id.
- **Updates:** a mutable delta beside the frozen FST, with tombstones for deletes, merged in the
  background.

### Configurations

Every engine runs twice. The **default** configuration is the engine as documented, given raw
fields. The **tuned** configuration may use only the knobs listed in the freeze file, and is
tuned on the tuning half of the queries alone, with at most 10 configurations tried per engine,
all of them logged. Tuned configurations may index a pre-normalised field and a `version_marked`
attribute produced by one shared function, so every engine gets the same help.

## Corpora

- **T0:** the real 340 tracks: shared metadata only (id, title, artist, album artist, album,
  duration, year, genre, track and disc number, format, lossless, explicit). No account data,
  storage keys, lyrics or audio. The export is kept local and uncommitted, and its MD5 was
  checked against one computed by the database.
- **T1 to T3:** T0 plus recordings sampled with a fixed seed from the MusicBrainz canonical dump
  of December 3, 2026 (CC0). The tiers are nested (T0 ⊂ T1 ⊂ T2 ⊂ T3), so a query's targets mean
  the same thing in every tier. The sample is stratified so that every tier holds other
  recordings of the same titles, version-marked titles, and Japanese, Chinese, Korean, Cyrillic
  and accented Latin metadata.
- **Private rows:** 10% of public rows are marked private and owned by an owner account. Each
  tier also holds canary rows: private copies of query targets with distinguishing titles. A
  listener's search must never return one.
- **Gaps, stated:** the canonical dump has no ISRC, so ISRC lookup is recorded as a capability,
  not measured. Romanised and native spellings of the same name are not linked in the data, so
  cross-script search is not measured.

## Queries and relevance labels

Queries are generated from the corpora by a seeded script, then reviewed. The script, its output
and the label rules are hashed into the freeze file before any candidate runs.

| Category | How it is built |
|---|---|
| Exact | `artist title` and `title artist` for sampled targets |
| Any order | First title word, then the artist; a title with words swapped |
| Title only | The title alone; every row with that title is labelled |
| Keystroke traces | Each prefix of `title artist` as typed, every character |
| Typos | Seeded single and double edits (substitution, deletion, insertion, transposition), including first-letter errors, in title or artist |
| Accents and punctuation | Folded forms of names that carry diacritics or symbols |
| Versions | A title with a version word (`edit`, `live`, `session`), and the plain title where several cuts exist |
| Ambiguous | Titles that several artists share, with and without the artist |
| Multilingual | Native-script titles and artists from public rows, with CJK prefixes |
| Album | An album name; its tracks are labelled |
| Degenerate | One character, punctuation only, no-match strings, 200 characters |

**Label rules,** applied by one script to every tier:

- Grade 3: the query's targets, and any row that is the same recording: same normalised title,
  same normalised primary artist and the same version words.
- Grade 1: another cut of the same song (same base title and artist, other version words), when
  the query names no version. When the query names a version, other cuts get grade 0.
- Title-only and ambiguous queries: every plain cut with that title gets grade 3, and its other
  cuts grade 1.
- Album queries: the album's tracks get grade 2.
- Everything else gets grade 0. No-match queries have no relevant rows.

**Against overfitting:** queries are split in half by a hash of their target, so every variant
of one target falls in the same half. Tuning sees only the tuning half. Reported relevance comes
from the other half alone. The default configurations run before any tuning.

## Measurements

| Dimension | Measure |
|---|---|
| Relevance | NDCG@10 (gain 2^grade − 1), MRR to the first grade-3 row, top-1 accuracy, recall@10 of grade-3 rows: overall and per category, per tier, on the held-out half |
| Instant search | Keystrokes until the target reaches first place and stays there |
| Version discrimination | Wrong cut first: rank 1 is grade 1 while a grade-3 row exists |
| Zero results | Share of answerable queries with no result; share of no-match queries with any result |
| Latency | p50, p95 and p99 per tier, warm (5 repetitions of every query and trace) and cold (the first 50 after a process restart with the page cache dropped). Servers are measured twice: engine-reported and from the client. |
| Concurrency | Servers at 1, 8 and 32 concurrent clients: throughput and p95 |
| Remote search | Server latency plus the measured round trip from this PC to the production region, compared with the 150 ms target |
| Startup | Process start to first answered query, with the index already built |
| Index construction | Wall time and CPU seconds from corpus file to searchable |
| Memory | Peak and steady resident memory of the process holding the index |
| CPU | CPU seconds for indexing and per 1,000 queries |
| Storage | Index size on disk |
| Synchronisation | 1,000 mixed inserts, edits, deletes and changes of `shared` at a steady rate while queries run: time until each is visible (p50, p95), and query p95 during the run. For embedded candidates also the size of the full and incremental downloads a client needs, raw and compressed. |
| Permissions | Listener, owner and signed-out callers; canary leaks; filter injection through the query; a scoped key reused after revocation. One leak disqualifies a configuration. |
| Hosting and maintenance | Resources needed to meet the targets at T2, the services, secrets, backups and upgrade steps each adds, and list prices with their source and date |

## Targets and decision rule

Fixed before the first run:

| Target | Value |
|---|---|
| Local search p95 at T1 | 10 ms |
| Local search p95 at T2 | 30 ms |
| Local search p95 at T3 | 100 ms |
| Remote library search, end to end, p95 | 150 ms |
| Relevance margin that justifies a new service | +0.05 NDCG@10 over the best simpler candidate at T2 |

1. A configuration that leaks a private row is out.
2. Candidates are compared at T2. T3 is headroom.
3. A candidate must meet its latency target at T2. Embedded candidates meet the local target on
   the client. Server candidates meet the remote target end to end.
4. Candidates are ordered from fewest to most moving parts: in-client code, an embedded library,
   PostgreSQL (already operated), then a new service. A candidate later in that order is chosen
   only with a margin of at least +0.05 NDCG@10, or when every earlier candidate misses a target
   or lacks a needed capability.
5. **Client sync is a separate gate for embedded candidates.** An embedded design means every
   client holds the catalogue. At T2 its full download, compressed, and its index build on the
   client are reported against provisional limits of 25 MB and 2 s. A candidate that fails them
   can still be chosen for a per-user subset, such as likes, playlists or offline tracks, but
   not as the catalogue search. The raw numbers are reported, so other limits can be applied.

## Environment and reproducibility

- **Machine:** one PC with a Ryzen 7 7800X3D and 31 GB, running WSL 2 with Ubuntu 24.04. Every
  candidate runs in the same distribution, kernel and ext4 filesystem. Servers and the
  in-process harness are pinned to the same set of physical cores. Remote clients run on
  separate cores.
- **Harness:** `musicat-search-bench`, a local repository outside every product repository.
  Raw production data, downloaded dumps and build output are ignored by git.
- **Commands:** one builds the corpora from seeds, one generates queries and labels, one runs a
  candidate and writes raw per-query records, and one summarises the records. Every figure in
  the results file can be recomputed from the raw records.
- **Network:** nothing a candidate does reaches production. The only production access is the
  one read-only T0 export, plus round-trip timing of an unauthenticated request to the
  project's gateway, which carries no data.

## Known limits

- One machine and one network path. Managed hosted engines may perform differently.
- MusicBrainz metadata is cleaner and more consistent than hand-tagged uploads.
- Labels come from rules. Disputed queries are listed with the results.
- Personalisation, popularity and merging across providers are not measured here.
