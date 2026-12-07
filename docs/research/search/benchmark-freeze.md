# Library search benchmark: freeze record

Frozen December 7, 2026, about 03:20 Pacific, **before any candidate was run, built or tuned**.
This commit's timestamp is the proof of order. Anything changed after this point is recorded
below under Amendments, with its reason, and its effect on results is stated in the results file.

## Hashes (SHA-256 unless noted)

| Artefact | Hash |
|---|---|
| `benchmark-methodology.md` (version 2) | `ac79c4f7be45bfa821459f5f36e3ac45ba1ca3d8f9277e0016113682bb837b97` |
| `corpus.jsonl` (1,000,300 rows) | `612173e279aa9e011cdd2b8ac6820cd419e5a2896b7bcb2f08cb8e716f8ca707` |
| `tiers.json` | `7186b9477dee3af5dbe342bcb1ac9c2e551318add319b5f4e1e27434406750df` |
| `queries.jsonl` (1,764 queries) | `9afde5c5539f55695404a036b107408557468fc8d83489500a64e05ef463d083` |
| `labels.jsonl` | `35bbc18565db9bdc230e5eb41b6fb82f6b190546f47508b41672e79c962b9cd8` |
| T0 export (MD5, checked against the database's own MD5) | `16904ebc62bcfb17924dee372ff84ca7` (file); `8145a39413cbbbc3073005481d9ce24d` (TSV body) |
| `scripts/textnorm.py` | `18937913b00da03389af86c8005983254f6d87dd7e0127f14d5612a33bf556fe` |
| `scripts/build_corpus.py` | `ff9963c878ea41857a6a1e7e80e1ab8e9f8eddcbbf0d57f4040dc7659309d984` |
| `scripts/make_queries.py` | `a6437f0343b21290f3beb670f3d58dd5c4f45aa66a7622dadfafb95e6c93cf0a` |
| MusicBrainz canonical dump 2026-12-03 (`.tar.zst`) | `0225d011c3fbde3b1bd0f7407510a0252dacabacf74d696174587495fff16c66` |

Seeds: corpus `20261207`, queries `20261208`. The corpus files, queries and labels stay
uncommitted, because they contain the real library's metadata. The scripts are in the local
`musicat-search-bench` repository.

## Corpora as built

| Tier | Rows (with 300 canaries) | Notes |
|---|---|---|
| T0 | 640 | 340 real tracks + 300 private canaries |
| T1 | 10,300 | + 5,000 hard distractors (other recordings of T0 titles and by T0 artists) + script quotas + uniform fill |
| T2 | 100,300 | |
| T3 | 1,000,300 | |

99,800 public rows are private. The script quotas per tier increment are 3% Han, 3% kana, 2%
Hangul, 3% Cyrillic and 4% accented Latin.

## Queries as generated

1,764 queries: 822 tuning and 942 held out, split by a hash of the target.

| Category | Count | Category | Count |
|---|---|---|---|
| keystroke (40 traces) | 930 | title_only | 120 |
| exact (real) | 177 | multilingual | 100 |
| typo1 / typo2 (real) | 83 / 9 | version / version_plain | 61 / 37 |
| any_order | 63 | ambiguous / ambiguous_artist | 30 / 30 |
| exact_public / typo_public | 30 / 25 | multilingual_prefix | 24 |
| accent | 23 | album | 6 |
| nomatch / degenerate | 10 / 6 | | |

Checks before freezing: every answerable query has a top-grade label in T1, T2 and T3. In T0,
public-target and multilingual queries have no target by construction and are excluded there,
and 3 `version_plain` queries have only other cuts because their plain cut exists only among the
public rows.

Two label-rule bugs were found by these checks, before any run, and fixed before this freeze:

1. A version word that belongs to a song's own title ("Live Forever", "Take Me Out") was read as
   a request for that version. That left two title-only queries with no correct answer.
2. Typed query text repeated the joined forms of punctuated words.

## Candidates and what each configuration may change

| Candidate | Default | Tuned: the only knobs allowed |
|---|---|---|
| A0, A0f, A0d | Verbatim ports (A0 at `f1bf42a4`, A0f at `21868b9a`, A0d at Desktop `819183d`) | None |
| A1 | The design in the methodology, implemented before any run | None. A1 runs as specified. |
| E1 Tantivy 0.27 | TEXT fields, default tokenizer, `QueryParser` OR, BM25 | Field boosts; prefix and fuzzy factors; plain-cut boost |
| E2 SQLite FTS5 (bundled with rusqlite 0.43) | unicode61, quoted words, `ORDER BY rank` | bm25 column weights; version penalty |
| P PostgreSQL 17.12 | Weighted `simple` tsvector on raw fields, `plainto_tsquery`, `ts_rank_cd` | ts_rank weights and normalisation; last-word prefix; trigram fallback on or off and its threshold; version penalty |
| M Meilisearch 1.60.0 | Four searchable fields, default ranking rules and typo settings | Ranking-rule order, including a `version_marked` sort; matching strategy; typo word-size thresholds; searchable order |
| S Typesense 30.2 | `query_by` the four fields, all other parameters default | `query_by_weights`; `num_typos`; `text_match_type`; `prioritize_exact_match`; `drop_tokens_threshold`; `typo_tokens_threshold`; `_text_match` buckets with `version_marked` sort |

Every tuned configuration may index the shared `fold_*` fields and `version_marked`, and may
fold the query with the shared normaliser. Each engine may try at most **10 tuned
configurations**, all evaluated on the tuning half only and all logged. The one reported is the
best on the tuning half by NDCG@10 at T2.

## Fixed numbers

- Primary metric: NDCG@10, gain 2^grade − 1, on the held-out half.
- Latency targets (p95): 10 ms at T1, 30 ms at T2, 100 ms at T3 for local search; 150 ms end to
  end for remote search.
- Relevance margin for a later candidate in the simplicity order: +0.05 NDCG@10 at T2.
- Provisional client-sync gate for embedded candidates at T2: at most 25 MB compressed for the
  full download, and at most 2 s for the index build.
- Repetitions: every query 5 times warm; the first 50 queries cold after a restart and a dropped
  page cache. At T3 a candidate whose single warm pass exceeds 15 minutes runs 2 repetitions,
  and this is noted with its results.

## Amendments

Each amendment says when it was made relative to the runs, and whether it can change a result.

1. **Freeze time.** The freeze commit (`323857b2`) is timestamped 03:06:35 Pacific, not "about
   03:20" as written above. The order is unchanged: no candidate had been built or run.
2. **Rust normaliser brought into line with `textnorm.py`** (before the default runs). The
   harness's first parity check over the whole corpus found that the Rust mirror (`normalise.rs`)
   folded differently from the Python that wrote the corpus and labels, in 1,113 of 4,001,200
   fields and 190 version flags. Causes: Rust dropped every combining mark, where Python drops
   only marks with a non-zero combining class (Myanmar and Thai spacing marks); Rust lowercased
   character by character, missing the final-sigma rule; Rust counted marks and enclosed letter
   symbols as word characters; and Rust cut a title at the first " - " even inside a bracket.
   Only the Rust side changed. The corpus, queries, labels and `textnorm.py` are unchanged and
   keep the hashes above. One field still differs: a row of random symbols, probably a Unicode
   version difference. Effect: A1 and the tuned configurations fold queries as the labels assume.
3. **How relevance is aggregated** (written before any T1–T3 result was seen; one T0 smoke
   summary of PostgreSQL had been seen). The methodology names the metrics but not how query
   groups combine. Headline relevance is the mean over answerable non-keystroke queries on the
   held-out half. Keystroke prefixes are reported separately as instant search, because 930
   prefixes would otherwise outweigh the 834 other queries. `nomatch` queries are scored by the
   share that return anything. `degenerate` queries only have to return without error. A query
   counts in a tier only if a grade-3 row exists inside that tier. Recall@10 divides by
   min(10, grade-3 rows in the tier).
4. **Tuning procedure** (fixed before any tuned run at T1–T3). The 10 variants per engine were
   committed in `musicat-search-bench` (`scripts/tuning-grid.json`, commit `9d0dfe6`) before
   any tuned or T2 result existed. Each runs once on the tuning half at T2. The best by NDCG@10
   there is the tuned configuration reported, and it then runs in full on every tier.
5. **No tuned runs for A0, A0f, A0d or A1.** They have no knobs. Their "tuned" row would repeat
   the default.
6. **Core pinning.** The process holding the candidate (a server, or the harness with an
   embedded engine) runs on CPUs 0–7: four physical cores and their SMT siblings. A server's
   client runs on CPUs 8–15.
7. **Client-sync payload approximation.** The corpus has no format, lossless, sample rate, bit
   depth, bitrate, explicit, track or disc values for MusicBrainz rows. The payload measurement
   fills them deterministically from the id, in the T0 library's proportions, so that each row
   has the listing's 15 columns. The real listing's bytes can differ slightly.
8. **Smoke tests.** Before the default runs, every engine ran once on T0 in both configurations
   to check that it works. Build and latency figures of those runs were seen. Relevance was seen
   for PostgreSQL only. Smoke results are not reported.
9. **Additional reporting, not additional criteria** (December 7, during the default runs, at
   the owner's request). Every run is also reported per category, with paired 95% bootstrap
   intervals against the best run in its tier (`stats.py`, seed 20261209, 10,000 resamples), and
   with its worst-case failures. The decision rule, metrics, thresholds and margins above are
   unchanged. The intervals say how firmly a margin is supported; they do not replace it. The
   held-out half stays the frozen benchmark's evaluation set. The human-reviewed queries
   ([validation plan](validation-plan.md)) are a separate final set, and neither is ever used
   for tuning.
10. **A concurrency run that fails is a result, and a rerun is reported beside it** (December 7,
    during the default runs, at the owner's instruction). Typesense's default configuration at
    T2 with 8 concurrent clients failed: the server answered `408 Request Timeout` and the harness
    stopped that run at the first error, as built. That failure is recorded in
    [benchmark-results.md](benchmark-results.md) as it happened and is never replaced. After the
    default runs finish, the harness's concurrency mode is changed to count errors and keep going,
    and that one run is repeated once, reported in its own row and labelled as a rerun. Other
    concurrency runs are not repeated. The error count becomes part of every concurrency result
    from then on; runs made before the change report it as "stopped at first error, none seen".
