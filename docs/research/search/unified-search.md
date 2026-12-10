# Musicat Unified Search — engineering research and handoff

December 7, 2026. Research snapshot; proposed designs, not deployed code or measured performance. Companion to Musicat Engineering Notes and Lyrics Research and Handoff.

## Product goals and constraints

- One search interface across Musicat uploads and supported external providers. Show authorized library results promptly, with independent progressive external results. Provider failures must not erase successful results.
- Keep Supabase/Postgres and R2 playback architecture. Selected uploads retain exact UUID playback; no silent substitution or title-based re-resolution. Preserve live, studio, acoustic, clean, edited and remastered versions as distinct unless verified evidence supports a link.
- Keep display metadata intact; search on normalized copies. Do not send private-upload metadata to external providers without explicit opt-in. Search authorization and playback authorization remain separate.
- Last reported roadmap: Step 3 Unified Search following PRs #5 and #6 in vincentt-cmd/musicat-native. Verify live branch/PR status before changes.

## Open-source references and lessons

| Reference | What to investigate or adopt |
|---|---|
| [MusicBrainz search architecture](https://musicbrainz.org/doc/Development/Search_Architecture), [schemas](https://github.com/metabrainz/mbsssss), [index synchronization](https://github.com/metabrainz/sir) | Separate recordings, works, releases and assets; entity-specific indexed fields, aliases, artist credits, duration and disambiguation. Solr/Lucene indexed search and PostgreSQL fallback. |
| [Meilisearch core](https://github.com/meilisearch/meilisearch/tree/main/crates/milli), [typo internals](https://github.com/meilisearch/documentation/blob/main/resources/internals/typo_tolerance.mdx) | Ordered ranking criteria, prefix search, token coverage, proximity, field importance, exactness; adaptive Damerau–Levenshtein-style typo tolerance. |
| [SearXNG orchestration](https://docs.searxng.org/_modules/searx/search.html), [aggregation](https://github.com/searxng/searxng/blob/master/searx/results.py) | Provider registration, concurrent execution, shared deadlines, suspension, result normalization and handling late results. Adapt to progressive UI rather than waiting for all providers. |
| [Nuclear](https://github.com/nukeop/nuclear), [provider registry](https://github.com/nukeop/nuclear/blob/master/packages/player/src/services/providersHost.ts) | Separate metadata, playback, discovery and playlist capabilities; typed source identifiers. Unlike active-provider selection, Musicat can search multiple providers concurrently. |
| [Typesense ranking](https://typesense.org/docs/guide/ranking-and-relevance.html), [source](https://github.com/typesense/typesense) | Multi-field relevance, token coverage, typo distance, proximity, field priority and relevance buckets for tie-breaking with popularity/personalization. |
| [Navidrome](https://github.com/navidrome/navidrome), [configuration](https://www.navidrome.org/docs/usage/configuration/options/) | Music-specific library search; SQLite FTS5/BM25 and legacy search. Investigate two-phase ID retrieval and detail hydration, permission filters, and CJK search handling. |
| [Polaris](https://github.com/agersant/polaris) | Rust music library indexing, multi-valued tags and structured field/Boolean searches; project targets collections of 100,000+ songs. |
| [Tantivy](https://github.com/quickwit-oss/tantivy) | Embeddable Rust full-text index; possible offline/local search later. Requires synchronization and per-account isolation. |
| [PostgreSQL trigram](https://www.postgresql.org/docs/current/pgtrgm.html), [Supabase full-text search](https://supabase.com/docs/guides/database/full-text-search) | Existing stack supports indexed candidate retrieval, weighted fields, prefix queries and fuzzy matching without separate hosted infrastructure. |

These are research references, not a completed line-by-line audit or license review. Verify source revisions and licenses before copying code; borrow architectural ideas first.

## Search representation and identity

Proposed derived search document: upload UUID or provider ID, original title, artist credits (array), album, aliases, version descriptors, duration_ms, optional ISRC, source and format. The database remains authoritative. Work identity, recording identity, release identity and playable asset identity are distinct. ISRC and duration are evidence, not unconditional proof of equivalence. Never merge by normalized title/artist alone.

Normalize case, accents, Unicode and punctuation using additional searchable variants (Beyoncé/beyonce, AC/DC/acdc, P!nk/pink, A$AP Rocky/asap rocky). Keep original text. Retain version tokens; support aliases and romanization when available. Avoid aggressive English stemming and stop-word deletion; test PostgreSQL `simple` configuration. CJK needs specific testing, not assumptions about whitespace segmentation.

## Retrieval and ranking

1. Retrieve bounded authorized candidates from exact normalized fields, indexed prefixes, full-text terms across title/artist/album, and trigram fuzzy matching. Union by stable source ID.
2. Rank candidates with ordered relevance features: exact title+artist and explicit version constraints, token coverage, prefix/typo cost, field relevance, proximity and exactness. Define deterministic tie-breakers; validate ordering against real queries rather than blindly using fixed weights.
3. Apply library preference, likes, listening frequency, recency, popularity or lossless availability only within comparable relevance tiers. An exact requested external match should not lose to an unrelated local song.
4. Hydrate detailed metadata only for selected rows. Return source and exact playback IDs; paginate deterministically.

Meilisearch-inspired initial typo thresholds: 0 edits for words 1–4 characters, 1 for 5–8, 2 for 9+. Treat initial-character errors conservatively; test short-name exceptions. Adjacent transpositions should be handled. These are candidate defaults, not tuned Musicat settings. Prefer token-level matching over whole-string edit distance. Permit terms across fields in any order. Prefix match the incomplete final token; avoid excessive remote requests for one-character queries.

## Federated execution

A provider registry exposes ID, capabilities and asynchronous search returning normalized batches or typed errors. Use existing Rust runtime and provider interfaces where possible. Search coordinator issues a generation ID, launches local and enabled external searches independently, emits provider-started/results/empty/error/timeout/completed events, and ignores events from obsolete generations. Cancel outstanding requests where supported; cap concurrency and per-provider/overall deadlines. Do not gate first visible results on join_all. Keep stable source sections or deterministic merging to minimize disruptive UI reordering.

Distinguish genuine empty results, timeout, offline, authentication failure, rate limit and cancellation. Respect provider retry rules; isolate failures. Cache by normalized query, provider, filters and authorization scope; expire and invalidate on library edits and account changes. Never share private results across users. Keep request/response telemetry free of credentials and private metadata.

## PostgreSQL-first implementation

Inspect actual schema and existing RLS before migrations. Use derived normalized fields, a weighted `tsvector` (GIN), `pg_trgm` indexed text (GIN or GiST as query requires), and suitable exact/prefix indexes. `unaccent` may require a maintained derived field rather than a naïve immutable generated-column expression. Use indexed predicates for retrieval; avoid similarity calculations on every row. Run `EXPLAIN (ANALYZE, BUFFERS)` against realistic data and RLS conditions. RPC should preserve invoker permissions and parameterize queries. Do not add a privileged search bypass. Keep indexes current on insert, metadata edit, deletion and visibility change.

Compare PostgreSQL with Meilisearch/Typesense only if quality or latency remains insufficient. Consider Tantivy for offline metadata search later; sync deletions and permission revocation, isolate per account and never treat cached results as playback authorization.

## Benchmark and acceptance plan

Build a labeled query corpus using actual Musicat library data and permitted external fixtures. Include:

- Exact: `george michael careless whisper`; reversed: `careless george michael`.
- Prefix: `cowboys ang`, `careless wh`; typos: `frnak ocean`, `careles wisper`.
- Accents/punctuation: `beyonce`, `asap rocky`, `acdc`, `pink white`.
- Ambiguous: `1999` (Prince vs Lizzy McAlpine); explicit artist should override personalization.
- Versions: Cowboys and Angels album vs edit; 1999 and Ceilings studio vs Bedroom Session; same-title distinct uploads.
- Multilingual/CJK, one-character, no-match, punctuation-only, repeated and rapidly changing queries.
- Permission tests: private tracks excluded for unauthorized accounts, cache account switch, deletion and revocation.
- Provider tests: slow/failed/empty/rate-limited source, out-of-order responses, cancellation, duplicate source IDs, stable exact playback selection.

Measure top-1 accuracy, MRR, NDCG@10, recall@10, wrong-recording merges, p50/p95/p99 search latency, time to first visible result, time to external completion, DB query cost and request volume. Compare cold and warm runs at realistic library sizes. Proposed—not measured—targets: cached search <20 ms, library backend <50 ms, first visible result <150 ms, debounce 100–150 ms, external timeout 3–5 s, zero wrong-recording merges in validation cases. Refine based on network and hardware measurements.

## Recommended sequence

1. Confirm branch, current search code and schema; document baseline behavior. Review relevant source files and pin revisions.
2. Implement authorized Postgres retrieval and ranking with a relevance fixture suite.
3. Implement provider registry/coordinator, cancellation and progressive UI; integrate only supported providers.
4. Preserve exact source identity through playback, playlists and lyrics. Test same-title uploads and failure isolation.
5. Benchmark and tune before adding personalization, local indexes or new services. Build and smoke-test packaged app before release.

No implementation, migrations, repository commits or production changes were performed by this research handoff. No comparative benchmark against Musicat has been run.
