# Musicat — Music recommendations and personalized discovery

**Engineering research / proposed architecture** · December 7, 2026  
**Target path:** `docs/research/recommendations.md`  
**Status:** Research only; no implementation or deployment authorized.

## 1. Executive decision

Build a **catalog-aware hybrid recommender**, not a collaborative-filtering-only product. Musicat can deliver meaningful discovery to its first listener by combining individually selected seeds, metadata, public aggregate listening relationships, audio similarity (when a suitable model is licensed), and explicit feedback. As first-party data becomes dense enough, add collaborative retrieval and learned ranking without replacing the rest of the system.

The strongest early differentiator is not the sophistication of a neural network: it is the ability to find relevant tracks in the user's actually playable library, support multiple musical tastes, distinguish familiarity from discovery, and react immediately to feedback. A global recommendation for an unavailable recording is a discovery lead, not a playable queue item. Exact-recording playback remains a separate authorization and resolution responsibility.

| Decision | Proposed choice | Reason / condition |
|---|---|---|
| First release | Metadata, per-user taste, public artist/recording relationships, diversity rules | Works even with one listener and no trained local model |
| Audio similarity | Offline, versioned embeddings and descriptive features | New or obscure uploads become discoverable without listens; license gate first |
| First collaborative model | Implicit ALS plus item/artist co-occurrence baseline | CPU-friendly, interpretable baseline and incremental user refresh |
| Hybrid learned model | LightFM benchmark | Can exploit shared item features; not automatically superior to late fusion |
| Deep/sequential models | RecBole experiments only until justified | Need representative interaction sequences and meaningful uplift |
| Recommendation serving | Versioned candidate sources, ranker, hard eligibility, constrained playlist assembly | Replace components independently; preserve privacy and playback correctness |
| Retrieval | Exact vector search first; benchmark pgvector HNSW or dedicated ANN later | Avoid premature infrastructure; verify recall under access filters |
| Deployment | Separate batch/ML worker; existing application API remains authoritative | Audio inference and training must never delay playback or sign-in |

**Evidence convention:** `[CODE]` = behavior directly observed in upstream source; `[DOC]` = upstream documentation or license statement; `[PROPOSAL]` = Musicat design, hypotheses or initial parameters; `[OPEN]` = unresolved validation or legal question. Source references S1–S20 are listed in §15. Links point to inspected branches rather than immutable commits; pin exact revisions and weight hashes before a prototype. This is static source inspection, not a performance benchmark, exhaustive audit, or a claim about the running upstream deployments.

## 2. Musicat constraints and success criteria

The supplied Musicat engineering notes (December 6, 2026, lines 7–28) describe a shared library, stable upload IDs, Musicat authentication, private tracks and membership rules, Supabase/Postgres, R2 media with authorized signed URLs, and durable background jobs. These are integration context, not assumptions that the existing stack is optimal for ML. The notes also distinguish studio/live/edit/remaster recordings. Their branch and deployment state has not been independently checked in this research.

Design for 100,000–1,000,000 accessible/catalog tracks as a planning range, initially one to dozens of listeners, ultimately a larger service. No minimum first-party user count is necessary for content/metadata retrieval; collaborative model activation depends on coverage, interaction overlap and measured performance, not an arbitrary number of accounts.

Primary surfaces: song radio, artist radio, personal discovery, familiar favorites/rediscovery, playlist continuation, related artists, new uploads matching taste. Keep group listening distinct from individual recommendations. User controls must include hide recording, hide artist, reset taste, disable personalization, change discovery intensity and undo negative feedback. Do not optimize simply for hours streamed; prioritize intentional listening, saved discoveries, diversity, relevance and reliable playback.

## 3. Source-level findings

### 3.1 ListenBrainz: batch CF, listening graph and separate serving

**[CODE, S1–S3]** In `listenbrainz_spark/recommendations/recording/train_models.py`, `preprocess_data` randomly splits processed interactions 5:1 with a fixed seed. `train_models` uses Spark ALS with implicit preferences, drops unknown factor predictions, tunes rank/regularization/confidence/iterations by cross-validation, and selects using RMSE. The file supports playcounts or transformed counts. `save_model` deletes the previous model before writing a new one. Musicat should instead publish an immutable validated model and atomically switch a pointer; a failed job must leave the previous generation available.

`recommend.py` includes `generate_recommendations`, which predicts over a candidate set. But the inspected `main` calls `get_raw_recommendations`, using `recommendForUserSubset` directly. `process_recommendations` maps internal numeric IDs to recording MBIDs, includes latest-listened timestamps, and materializes ranked data; results carry model provenance in queue messages. The older four-stage README describes favorite and similar-artist candidate sets; do not assume this remains the live default. Some adjacent source files (`create_dataframes.py`, `discovery.py`) could not be fetched; the exact count transformation was not verified.

**[CODE, S3]** `listenbrainz_spark/similarity/artist.py::build_sessioned_index` builds artist relationships using listening sessions. It estimates inter-track gaps from timestamp and previous duration, substitutes 180 seconds when duration is absent, and infers skips using a configurable threshold. It weights featured artists at 0.25, excludes same artist/credit pairs, caps contributions per listener/pair, then thresholds and ranks aggregate pairs. Pair keys are lexicographically ordered, not chronological transitions. The SQL ranks by one side of the pair; do not blindly interpret its result as an already symmetric top-K graph. The code notes an unresolved issue around unmatched recordings affecting sessions.

**[DOC, S4–S6]** ListenBrainz exposes recommendation data with MBIDs and scores. Public dumps are CC0; full and incremental dumps have separate publication lifecycles, and incremental dumps do not fully represent deletions. Current docs also describe ClickHouse alongside Spark, so the older Postgres/Spark/CouchDB overview is not a complete present-day topology.

**Borrow:** materialized offline results, explicit model/version metadata, bounded graph edges, known-vs-new distinction, session-aware similarity. **Avoid:** RMSE-only selection, random splits as sole validation, requiring an external service request for every feed, using external canonicalization to merge playable assets, copying copyleft code without review. GPL-2.0-or-later server notice; public dataset rights are separate.

### 3.2 Troi: composable music playlist generation

**[CODE, S7]** `troi/filters.py` defines composable recording/playlist filters. `ArtistCreditFilterElement.read` includes/excludes artist credits and skips missing credit identifiers. `ArtistCreditLimiterElement` is a separate limiter rather than part of the collaborative model. `troi/core.py` discovers playlist patches and exposes patch arguments through a CLI. **[DOC]** The repository describes API-fed patches for radio, periodic playlists and resolving global recording IDs against local/Subsonic libraries with metadata/fuzzy fallbacks.

Musicat should borrow the architecture of independent candidate generators, transformations and output assembly. The general resolver described by Troi is too permissive for automatic playback of specific cuts; use verified identity relations and an explicit source resolver instead. Keep an unresolved-item report for discovery outside the catalog. Troi's repository LICENSE contains GPLv2; confirm individual file notices and any later-version election before reuse. A few GitHub directory pages were unavailable; the filters and core were inspected via raw source, not all playlist patches.

### 3.3 LightFM: feature-aware matrix factorization

**[CODE, S8]** `lightfm/lightfm.py::LightFM` represents each user and item with the sum of learned latent vectors for their features, including optional identity features. With no feature matrices it reduces to conventional factorization. Prediction uses user/item representations plus biases. Its Python interface delegates training to compiled routines for logistic, BPR, WARP and k-OS WARP losses. WARP repeatedly samples until it finds a ranking violation; BPR compares positive and sampled negative items; logistic can use explicitly labeled negative examples. Feature weight normalization and identity-vs-metadata settings change the relative importance of each signal.

A new item can be represented by existing learned artist/genre/other features even with no interactions. A new user needs known user features or a new representation inferred/trained from preference data; an unseen unique identity is not a magic cold-start embedding. Adding feature vocabulary changes model dimensions and needs migration/retraining, not merely inserting a row in SQL. With tiny Musicat history, feature coefficients may be poorly estimated. Public pretraining or a simpler fixed content representation can work better.

**Use:** benchmark WARP/BPR over weighted interaction matrices with sparse artist, tag, decade, language and audio-derived features. Do not one-hot every audio float; discretize or use a separately calibrated audio retriever. Use the same train/test split as ALS and measure warm/cold users/items separately. Apache-2.0 code license; inspect dependency and dataset terms.

### 3.4 Implicit: practical CF baseline

**[CODE, S9–S10]** `implicit/cpu/als.py::fit` alternates user and item solves on sparse matrices. `recalculate_user` computes fresh user factors against fixed item factors using cached Gram products and a native least-squares solver. `partial_fit_users` writes selected factors and invalidates affected caches; `partial_fit_items` has an analogous update path. The public factory chooses CPU or GPU backend. `nearest_neighbours.py::bm25_weight` uses row-length normalization and inverse-frequency weighting; TF-IDF/cosine alternatives are also provided.

This supports a useful architecture: global item factors published periodically, new Musicat user vectors fit against them on demand from their known mapped interactions, and immediate local preference changes captured outside the model. Do not combine factor vectors trained in different runs without alignment. A user update is not a full retraining of item relationships, nor does it insert useful information about an entirely unknown item. BM25 can reduce domination by prolific listeners/popular items, but verify orientation and confidence semantics rather than applying it blindly to ALS input. MIT license.

**[PROPOSAL]** Compare item-item BM25 and ALS (32/64/128 factors, 10–30 iterations, tune alpha/regularization). For the first public-data experiment, train on a catalog-matched public matrix and retain factors only for verified mapped items. Artist-level ALS may have more coverage than recording-level ALS; evaluate both independently. Do not treat user identities in public dumps as Musicat accounts.

### 3.5 RecBole: experimental harness, not a production dependency by default

**[CODE, S11–S12]** `recbole/model/sequential_recommender/sasrec.py::forward` combines item and position embeddings, masked transformer encoding and the final non-padding sequence representation. Its loss uses pairwise BPR or cross-entropy over item logits; `full_sort_predict` multiplies the sequence embedding by the full item matrix. This is an offline benchmark path, not a reason to scan a million items for every API call. `general_recommender/lightgcn.py::forward` propagates concatenated user/item factors via sparse normalized adjacency and aggregates layer representations; item/user ID embeddings require observed graph connectivity.

**[DOC]** RecBole supplies unified dataset formats and evaluation infrastructure. MIT code license; datasets and research checkpoints may have their own restrictions. Use for reproducible comparisons: BPR, LightGCN, SASRec, and optional content-aware or session models. Sequence models need careful masking, session ordering and explicit distinction between user-selected, album-ordered and autoplay tracks. Benchmark against simple transitions before any transformer investment. No assertion is made that all RecBole model implementations were inspected.

### 3.6 Essentia and MusiCNN: audio analysis is not recommendation by itself

**[CODE, S13]** `src/algorithms/machinelearning/tensorflowpredictmusicnn.cpp` creates a streaming pipeline: frame cutter → model-specific audio features → tensor batching → TensorFlow prediction → output conversion. The input contract specifies 16 kHz signal; configurable patch and batch settings and output node permit extracting learned features as well as predictions. The standard wrapper rejects empty input. Audio model inference is separate from playback decoding and ranking.

**[DOC, S14–S15]** Essentia provides DSP, rhythm, tonal and learned music descriptors. Its repository is AGPLv3, and its model catalog says MTG-created pretrained models are CC BY-NC-SA 4.0 with proprietary licensing available. **An open-source extractor does not make its weights commercially usable.** A hosted modified AGPL service may trigger network source obligations; a microservice boundary is not automatic clearance. Obtain written commercial rights or choose another legally cleared model. Discogs-EffNet and MusiCNN are valuable evaluation candidates, not approved production choices. Consider model-specific training domain (genre/style vs tagging vs acoustic similarity) and measure Musicat retrieval quality rather than published tag accuracy alone.

### 3.7 Original musicnn project

**[CODE, S16]** `musicnn/extractor.py::extractor` defaults to a three-second input, selects MTT/MSD labels by model name, converts durations into frame counts, and exposes a time-varying taggram and intermediate layer features (including mean/max pooling and penultimate layers). VGG variants constrain input length to three seconds. Aggregation of patch embeddings into a track vector is a separate decision. The extractor's overlap naming should be tested against actual frame stride before assuming it means fractional overlap. Its TensorFlow-era implementation is an evaluation reference; verify packaging, dependency compatibility and memory behavior before adoption.

**[DOC, S17]** Repository code has ISC license. Verify the individual pretrained checkpoint provenance and rights, including training datasets (MagnaTagATune/MSD-derived resources). Do not assume the repository code license clears separately distributed MTG model weights. Original musicnn and Essentia-converted models must be considered separately.

### 3.8 Additional references: LAION CLAP and pgvector

**[CODE, S18]** CLAP's `src/laion_clap/hook.py` exposes audio and text embeddings. File input is loaded at 48 kHz; inference prepares 480,000-sample inputs using fusion or random truncation and repeat-padding. The data-input path expects mono waveforms, and text uses a tokenizer and a separate encoder. For reproducible track retrieval, Musicat should select deterministic windows and aggregate them rather than depend on random cropping. CLAP permits natural-language discovery experiments, but generic audio/text training may underperform a music-specific encoder for subtle genres or musical structure. **[DOC, S19]** Repository license CC0; verify exact checkpoint and training-data/use restrictions before shipping.

**[DOC, S20]** pgvector supports exact search and HNSW/IVFFlat approximate retrieval. With approximate indexes, filtering after scanning can lead to short candidate lists; iterative scans can improve coverage at additional cost. Tenant filters and permissions make this material. Benchmark exact eligible-set search first; use isolated indexes or prefiltering for private scopes, bounded oversampling and exact fallback. FAISS, Qdrant, and in-process exact NumPy/BLAS are credible alternative implementations to benchmark, but their internals were not audited in this pass.

## 4. Algorithm comparison and activation

| Approach | One/few users | New item | Strength | Weakness |
|---|---|---|---|---|
| Popularity/curated | Strong nonpersonal fallback | New-upload lane | Cheap, controllable | Mainstream bias, no taste |
| Metadata TF-IDF/weighted graph | Strong with seed | Yes | Explainable, instant | Sparse/noisy tags, artist repetition |
| Audio embeddings | Strong with seed | Yes after analysis | Long-tail and acoustic similarity | Model mismatch, cost, rights |
| Public co-listen graph | Strong if mapped | Only mapped | Community taste independent of Musicat size | Coverage, domain/popularity bias |
| Local item co-occurrence | Weak early | No | Cheap and intuitive | Sparse graph and exposure bias |
| Implicit ALS/BPR | Weak locally; public pretraining viable | No factor without data | Strong warm ranking | Cold start, batch staleness |
| LightFM | Conditional | Yes with known features | Learned metadata + collaborative representation | Sparse learning, feature vocab changes |
| LightGCN | Weak early | No isolated-item evidence | Multi-hop graph relations | Training/serving cost, sparse nodes |
| SASRec/sequence model | Weak early | Usually no ID embedding | Session intent, order | Sequence bias, data hungry |
| Hybrid candidate union + rank | Strong | Yes via content | Graceful missing signals, modular | Calibration and complexity |

Do not select by model family prestige. Candidate recall is a ceiling on ranker quality. Begin with a simple baseline and a public graph, then add channels through ablation. First-party CF activates only when a time-held-out evaluation shows improvement over the strongest non-CF baseline across multiple cohorts and sufficient usable item coverage. As a proposed warning threshold, investigate if fewer than 20% of catalog-matched items have any useful cross-user overlap; do not use that number as a hard law or a claim about current Musicat data.

## 5. Identity, catalog and public data

**[PROPOSAL]** Preserve three layers: (1) immutable playable asset/upload ID, (2) Musicat recording ID representing a specific performance/cut, (3) external IDs and optionally verified recording-family relationships for taste aggregation. The recommender consumes a versioned mapping of MBID/ISRC/provider IDs, confidence, evidence and review state. Artist IDs likewise distinguish aliases from different artists sharing names, and preserve credited roles. The identity subsystem owns mapping decisions, not the recommender.

A listening event remains tied to the original exact recording and asset; optional verified family-level feature aggregation may improve sparse taste modeling, but never authorizes substituting another edit. Discovery dedupe can suppress near-identical versions unless the user asks for variants. Album-edition uniqueness and track identity are separate. Treat unresolved metadata as lower confidence; allow audio-based discovery from a private upload only within its permitted scope.

### Bootstrap public signals

1. Prefer officially published, licensed aggregate artist/recording similarity or derive aggregates from ListenBrainz CC0 dumps. Download via official channels. Do not upload Musicat histories or private metadata by default.
2. Import MusicBrainz core CC0 data and canonical mapping with provenance. Supplementary data may carry noncommercial/share-alike terms; partition by license and confirm relevant fields. External canonical IDs are for feature aggregation, not asset deduplication.
3. Normalize external edges using shrinkage and source-specific calibration; retain top-K per source and direction. Store dataset snapshot date, algorithm, support and mapping coverage. Measure success by eligible recording coverage and candidate recall, not raw import row count.
4. For ALS pretraining, filter public listens to mapped catalog/artist vocabulary, build anonymized internal integer IDs, cap repetitions, and train on public users only. Fold a Musicat listener into the fixed public item space with their own interactions (never publish their history or link identities). Cold unmapped items still use content.
5. Ingest daily increments where documented, periodically reconcile with full snapshots to account for deletions. Prefer precomputed aggregates and strip unnecessary personal data. Review jurisdictional privacy implications even when a data license permits use. API integrations need rate limiting, contact User-Agent, cache and circuit breaker; no synchronous remote requirement for radio.

Datasets for experimental comparison: ListenBrainz CC0 as primary; Music Listening Histories Dataset+ as candidate after per-file terms review; Million Song Dataset/Last.fm, Spotify Million Playlist Dataset and MTG-Jamendo as optional research references only after checking dataset agreements, audio availability and redistribution limits. No third-party audio corpus or API-derived data is automatically licensed for model training or production use.

## 6. Listening events and taste representation

**[PROPOSAL]** Store append-only, authenticated playback facts and explicit feedback, then derive versioned training labels. This is a logical contract, not migration SQL.

| Entity | Essential fields |
|---|---|
| play session | user, play_id, device/session ID, recording_id, asset_id, origin (manual/search/playlist/album/radio/group), source recommendation ID, start/end times, termination reason |
| progress | event UUID, sequence, occurrence time, server receipt time, monotonic actual audible duration delta, position, duration, seek/buffer/pause flags |
| preference | user, target recording/artist, action (like/unlike/hide/unhide/save), timestamp, scope |
| impression | request ID, item ID, surface, position, generator/model versions, displayed/visible time, experiment assignment, propensity if randomized |
| derived user-item | user, recording, positive confidence, negative evidence, last play/save/skip, counts and source mix, feature watermark |

Count audible playback, not position jumps. Coalesce progress reports on interval and stop; exclude buffered time, pause, seeking and transport failures. Idempotency: unique event UUID and per-play sequence, de-duplicate replay; cumulative progress needs max/monotonic reconciliation rather than double counting. Offline events carry client and server times; tolerate bounded skew, handle late arrivals with recomputation. Only a valid authenticated playback session can write events. Group host actions must not become a false individual dislike for every participant. For group listening, each listener's actual audible time is recorded separately; host/remote-autoplay provenance retained.

Initial label hypotheses (not measured): explicit like/save +4; deliberate replay +2; qualified manual listen +1; qualified autoplay +0.4; early intentional skip -0.5; explicit hide is a hard exclusion; seek, network failure, accidental starts, device changes and incomplete telemetry are neutral. Define qualification initially as >= min(30 seconds, 50% duration) of actual audible time, with a separate high-completion feature >= 80%; test short clips and long-form audio. Do not interpret a skip near track end as strong dislike. Treat absent interaction as unknown, not an explicit negative; record exposure to reduce feedback-loop bias. Unlikes reverse the explicit signal but do not automatically become hates.

For long-term profile use decayed positive/negative aggregates, e.g. `w_ui = sum(event_weight × exp(-ln(2) × age_days / half_life))`, cap per item/day, log-scale repeated playcounts. Maintain long-term (90-day half life), recent (14-day), session (last 3–10 relevant tracks) and explicit preference vectors. These are initial tuning values; preserve long-term likes separately from decaying playback counts. Prevent a looped song or unattended radio from dominating.

For each representation (metadata/audio/public factors), build normalized centroids of positive seeds and separate negative affinities. If a listener enjoys unrelated genres, cluster seed vectors or use several representative anchors, retrieve neighbors for each, and merge results. A single average of metal and jazz can yield an unhelpful midpoint. Blend long and short-term intent per surface; radio emphasizes the seed and session, discovery uses multiple stable taste clusters, playlist continuation uses the playlist as primary context. New user onboarding can ask for 3–10 optional artists/tracks or import a permitted history, but must work without it. Immediate feedback updates a cached profile or session overlay without retraining global models.

## 7. Audio feature extraction and storage

**[PROPOSAL]** Run on ingest or when a licensed model changes. Never analyze audio in the interactive request or desktop playback path. Analyze only media Musicat is authorized to process; do not download external audio merely for recommendations. Private uploads default to scoped processing with no external disclosure or global model contribution.

Pipeline:

- A durable job references asset checksum, analysis model version, preprocessing version and access scope. Fetch authorized object, decode lossless or compressed source to float PCM, downmix and resample exactly as model requires. Preserve original audio unchanged. Enforce input length, memory and decode limits; isolate untrusted decoder inputs. Do not store intermediate audio unless necessary and permitted.
- For a learned model, sample deterministic windows across intro/middle/outro or uniformly across musical duration. Compare 3 × 10 seconds, 6 × 10 seconds and full-track pooling; for MusiCNN use its expected patches. Trim only detected leading/trailing silence in the analysis copy; document gain normalization, crop policy and resampler. Preserve optional per-section vectors if track variability materially improves retrieval.
- Pool embeddings (normalized mean, optionally variance or multiple section centroids), L2-normalize and reject NaN/zero vectors. Test duplicate versions, remasters, long intros, speech, live tracks, stereo/downmix failures and extremely short tracks. Audio embedding similarity is not a fingerprint or a proof of recording identity.
- Separately extract descriptive features such as tempo (including half/double ambiguities), key/mode with confidence, loudness, spectral centroid, timbre, rhythm and tags. Normalize continuous features using frozen training statistics; use cyclic key distances and tempo-aware differences. Avoid representing uncertain predictions as objective truth. Instrumentation and mood tags should include model confidence.
- Record `recording_id`, `asset_hash`, model ID/version, checkpoint SHA-256, preprocessing signature, dimensions, scope, vector, descriptive features, job status, computed time and license approval ID. Never mix embedding spaces. Reuse analysis for identical authorized bytes only within policy; revocation must not expose the existence of a private asset via shared caches.
- An atomic publication makes the new embedding visible only after validation. Keep old model/index readable during rollout. Retry transient failures with bounded backoff; record unsupported formats as terminal failures, not empty embeddings. Run shadow evaluation before backfill/promotion.

Recommended bake-off: metadata-only baseline; a legally cleared handcrafted DSP feature vector; original MusiCNN penultimate embeddings (rights pending); Essentia Discogs-EffNet (research or licensed); CLAP music checkpoint (rights pending). For each, sample 300–1,000 tracks stratified by genre/era/language/popularity/version and assess human relevance of top 10 neighbors, cross-genre errors, CPU/GPU time per track, RAM, coverage and stability. Do not select on tag classification accuracy alone. Train a Musicat-specific encoder only if off-the-shelf models and lightweight feature learning demonstrably fail and training audio rights are established.

## 8. Retrieval, hybrid ranking and playlist assembly

### 8.1 Architecture and request path

```text
Authorized catalog / identity map        Playback + feedback + impressions
         |                                        |
         v                                        v
  Feature / graph jobs                    Event log and rollups
         |                                        |
  Audio, metadata, public graph <--- offline training / evaluation
         |                                        |
         +------------ versioned snapshots ------+
                              |
Request: user, context, policy, surface, seed(s), cursor
                              |
                 Load authorized scope + profile
                              |
        Parallel candidate generators (bounded, optional)
    metadata | audio | public graph | CF | session | discovery
                              |
           Merge by recording ID + provenance; eligibility
                              |
              Calibrate, rank, diversify, sequence
                              |
           Re-authorize and resolve exact playable asset
                              |
            Results + impression IDs; feedback loop
```

Separate candidate, scoring and assembly interfaces. Candidate generators accept versioned snapshots, seed/context and an eligibility scope; return recording ID, source-specific raw score, source rank, support, reason token and model ID. They must never return an audio URL. Query independent channels concurrently within a deadline and skip unavailable channels. Cache the resulting bounded candidate set and reasons, not signed links. Validate access during retrieval and again before response/playback. User-specific availability and explicit hides are hard constraints, not weak ranking features.

### 8.2 Candidate channels and budgets

Initial illustrative quotas before deduplication: metadata/tag neighbors 100; audio neighbors 150 (several seed vectors); public artist graph 100 and recording graph 100; personal/CF 150; session transitions 75; new/rediscovery 50 each. Bound the combined pool to ~600–900 after merge, then return 20–50. Each channel contributes even if another is down. Apply eligibility inside the retriever when practical, and refill to minimum source diversity if filtering removes many entries. Quotas, deadlines and relevance floors are tuning knobs.

- Metadata: weighted artist, genre/style, era, language, credits and album/release context. Use sparse TF-IDF/cosine, with very common genres downweighted. Exact artist matches are helpful but should not crowd out discovery. Do not infer genre from name alone.
- Artist graph: for each strong seed, expand one-hop neighbors; weight by seed affinity, edge score/support and popularity penalty. Use each artist's best eligible recordings from metadata/audio/public signals, not just most streamed song. Avoid unrestricted graph expansion or self-loops. Main artist and featured artist weights can differ.
- Public recording graph / local co-listens: aggregate per listener or session, use capped contributions and Bayesian shrinkage `support/(support + k)`, optionally cosine or positive PMI. Rank both directions deliberately. Avoid same-album adjacency dominance by comparing album-origin sessions separately. Do not count group sessions as independent votes by every member when actions are shared.
- Audio: query normalized user anchors, seed track and playlist segments. For fresh uploads, no listen history is required; compare only same model version. Use exact or ANN retrieval and retain distance and rank.
- CF: item-item neighbors, ALS user-to-item factors, LightFM as experimental channel. Restrict to compatible model vocabulary. Do not require local activity if a public factor space can be folded in. Add sequence transition counts with recency/distance decay before neural models.
- Exploration: recently ingested items matching broad taste, long-tail items, curated collections and underexposed eligible artists. Avoid arbitrary random items unrelated to intent. Separate unknown from previously seen-but-not-played.

### 8.3 Ranking

Candidate scores have incompatible distributions. A 0.8 cosine is not a 0.8 probability and an ALS dot product is unbounded. Start with weighted reciprocal rank fusion: `RRF(i) = Σ_s w_s / (60 + rank_s(i))`, where missing channels contribute zero and ranks start at 1. For a channel that emits too few or very weak results, suppress it via coverage/confidence rather than blindly normalize noise. Track independent provenance; correlated external sources should not receive duplicate votes merely because multiple APIs expose the same dataset.

Alternative interpretable ranker: normalize source scores by per-source empirical percentile or held-out calibration; combine relevance, personal affinity, seed similarity, novelty/familiarity fit, quality of identity mapping and penalties. Keep a missingness feature per channel. Illustrative weights for **song radio**: 0.40 seed/content, 0.20 artist/public graph, 0.20 session affinity, 0.10 personal taste, 0.10 exploration relevance; for **personal discovery** shift toward long-term taste, public graph and novelty. Renormalize among available trustworthy signals but maintain minimum relevance. ALS weight begins at zero and is added only after evaluation. No weights are validated on Musicat data yet.

Use explicit dislikes as hard filters and soft negative taste only for related items (e.g., repeated intentional skips in a comparable context). Penalize recent overexposure and excessive popularity, but do not punish wanted favorites on the familiar surface. Do not let novelty override relevance. Score reasons from actual winning signals: “Similar sound to X”, “From an artist related to Y”, “More from your liked tracks”. Avoid claiming that friends listened or naming private seeds unless explicitly allowed.

As exposure and outcome labels accumulate, train a regularized logistic model or gradient-boosted ranker against the same candidate union. Features: channel scores/ranks/missingness, recency/frequency, source context, artist affinity, popularity buckets, novelty, distance, support, display position/exposure history. Optimize a combination of qualified listen, save/like, intentional skip and hide. Keep hard constraints outside the learned model. Split training by request/session and time; include position bias and logged randomized exploration propensities where applicable. Gradient-boosted ranking is not automatically causal; use online testing and bias monitoring.

### 8.4 Diversity and continuation

After ranking, select items greedily with maximal marginal relevance: `MMR(i) = λ relevance(i) − (1−λ) max similarity(i,j)` for selected j. Use calibrated relevance and content/artist similarity on comparable scales. Initial λ = 0.8; experiment. Also enforce artist/album caps, repeated-recording-family constraints and recent-play suppression. Example soft targets for 30-track discovery: no more than two per primary artist, avoid adjacent same artist, at least 20% relevant unfamiliar tracks when available. Hard authorization, explicit hides and exact recording constraints are never relaxed; soft diversity can be relaxed transparently if the eligible catalog is small. Keep deterministic tie-breaking and session seed to avoid reshuffling on pagination.

Playlist continuation has two objectives: **set coherence** and **next-track coherence**. Preserve the user's selected order. For a playlist seed of 1–5 tracks, expand each seed and the last track; for a larger eclectic playlist, cluster seeds and allocate proportional retrieval budgets. Blend playlist-wide profile with the most recent 3–5 entries, avoid existing recordings and unintended near-duplicates. For generated order, evaluate transition smoothness (tempo ratio, energy change, tonal compatibility if confident), artist spacing and diversity. Do not force harmonic mixing on ordinary radio or modify user-authored ordering. Compare simple session/playlist co-occurrence and item embeddings against SASRec, not just next-item hit rate. Album playback and repeat modes remain explicit player controls; autoplay must not override them.

## 9. Serving, persistence and scaling

**[PROPOSAL]** Existing Postgres can serve operational metadata, permissions, rollups, graph edges, jobs and materialized recommendations. Evaluate a standalone Python ML worker for native libraries and CPU/GPU processing, not a requirement for the TypeScript request path. Training artifacts live in an access-controlled object store; the recommendation service loads validated immutable snapshots. Existing Postgres durable jobs are a reasonable starting point, with lease, heartbeat, retry, idempotency and an outbox. Do not add Spark/Kafka/Redis until evidence supports operational cost.

Logical storage (names illustrative; reconcile with live schema before creating anything):

| Store | Key and purpose |
|---|---|
| `recommendation_events` | user + event UUID; immutable observations; time partition as required |
| `user_recording_affinity` | user + recording + feature version; sparse aggregates |
| `taste_profiles` | user + scope + model + profile generation; multiple anchors |
| `recording_features` | recording + asset hash + model/preprocess/scope; descriptor and vector |
| `similarity_edges` | source type + scope + model + from/to ID; score/support/snapshot |
| `model_registry` | version, data cutoff, mapping version, code/weight hashes, evaluation, rights, state |
| `recommendation_runs/items` | user/scope/surface/context, model/profile/catalog/permission generation, rank, reason, expiry |
| `impressions` | request/item/position; feedback join keys; limited retention |

Indexes: user/time for events, user/recording for aggregates, source/from/score for neighbors, recording and scope for eligibility, vector index per model/version/access partition as appropriate. Never build a dense user-by-track matrix or all-pairs track table. Use compact sparse CSR for training, Parquet for snapshots, contiguous integer mappings pinned to model version, versioned top-K adjacency lists, bounded per-user materializations with TTL. Batch computation should read consistent snapshot watermarks and publish only complete validated outputs. Handle late-arriving events and mapping edits through incremental recomputation, not destructive rewrites of historical facts.

### Retrieval alternatives

| Option | Suitable phase | Trade-offs |
|---|---|---|
| Exact NumPy/BLAS / flat index | Initial or small eligible subset | Simple, ground truth, memory scan scales linearly |
| pgvector exact/HNSW | Early to medium | Transactional catalog joins and fewer services; filter recall, DB load and index overhead |
| FAISS process or separate service | Larger high-QPS static snapshots | Efficient ANN and batch scoring; custom persistence, access filtering and rebuilds |
| Qdrant or other dedicated vector DB | High QPS / advanced filtering | Independent capacity and metadata filters; new consistency and operational burden |
| Spark/distributed CF | Very large interactions beyond single node | Distributed training; heavy operational costs and batch latency |

At 100k–1M tracks, 256-dimensional float32 vectors occupy ~102 MB–1.024 GB decimal before indexes/row overhead; 512 dimensions double that. 64-factor CF items cost 25.6–256 MB; 100k users × 64 factors add 25.6 MB. Float16 halves raw storage if quality permits. Top-100 neighbors for 1M recordings require 100M directed edges: compact 4-byte ID + 4-byte score = 800 MB before support, database overhead and indexes. Avoid naive SQL rows for all model variants if that exceeds measured budget; compress/version snapshots, materialize hot subsets, keep bounded edge counts. A million 256-dimensional exact comparisons touch ~1 GB per single query, so high request concurrency may warrant ANN or partitioned candidate retrieval even if the vectors fit in memory.

Audio analysis capacity example: at 1 second wall-clock inference/track, 1M tracks take 11.6 serial days or idealized 1.45 days with 8 equal workers; at 10 seconds, 116 serial days. Actual throughput may be decode, object bandwidth, batching, GPU or CPU constrained. If average source object is 25 MB, reading 1M once is 25 TB; use authorized local/cache proximity, bounded retries, and budget bandwidth before full backfill. These are arithmetic examples, not benchmarks or actual Musicat catalog size/cost.

### Freshness and latency targets (proposed)

- Immediate feedback overlay on next request; preference and new-upload metadata visible within 1 minute under normal online operation; audio async and SLA based on measured queue throughput.
- Personal discovery precompute daily or on meaningful taste changes, weekly snapshots for long-term mixes. Candidate graph/public factors refresh on a dataset-aware schedule; user fold-in as needed; local model retraining nightly/weekly only if justified.
- Cached recommendation API p95 < 100 ms backend; cold online generation p95 < 350 ms for 30 items, excluding client RTT and audio delivery. Initial p99 budget 750 ms with graceful fallback. Benchmark 1, 10, 50 and 200 concurrent requests across catalog tiers; do not promise these targets before validation.
- Cache key includes user, access/policy generation, profile, surface, seed/cursor, catalog/mapping and model versions. Separate public candidate cache from private personalized outputs. Serve stale within a bounded period only after reauthorization; do not serve stale private content after permission revocation. Never expose recommendation cache via public CDN.

## 10. Privacy, rights and failure modes

Recommendation inference is sensitive: titles, artist names, embeddings, candidate scores, counts, similarity edges and even absence/presence can reveal private recordings and personal listening histories. Use scoped features and separate global/public vs user/library-private candidate graphs. Global models must exclude private or non-consenting events unless there is explicit appropriate authorization and a feasible deletion strategy. A shared library does not imply permission to expose who listened to what.

Every stage must enforce current user eligibility (account membership, private-track ACL, asset availability, region/provider rights, explicit-content preference where reliably labeled). Hard exclusions first and final. Use internal numeric IDs only inside trusted worker/model contexts. Service-role workers bypassing RLS must explicitly authorize and never return unchecked data. Per-user result caches invalidated by a monotonic permission epoch; revocation cancels queued jobs, invalidates caches and deletes scoped materializations. At playback, authoritative media service checks again before signed URL issuance. Existing URLs may survive until expiry; short TTL and revocation semantics should match playback policy.

Privacy controls: personalization opt-out, reset, private listening, export/delete history, explicit opt-in for importing or publishing external scrobbles, no unnecessary identity linking. Suggested initial retention: raw progress 30–90 days, derived qualified events according to user history policy, recommendation impressions 90 days; confirm legal/product requirements and user-visible policy before release. Deletion must invalidate profile/caches immediately, remove eligible training rows, and rebuild affected models/aggregates according to documented SLA; global factors cannot be perfectly erased simply by deleting a row. Keep backups with scoped expiry, deletion tombstones and restore-time suppression. Train on pseudonymous identifiers, encrypt transport/storage, least-privilege jobs, audit access. Do not log raw song history in application traces. Enforce minimum distinct-user support for public/local shared graph evidence; no “users like you” reason for small cohorts.

Failure matrix:

| Failure | Expected result |
|---|---|
| No user history | Optional onboarding or curated/popular/new library mix, clearly not personalized |
| No external mapping | Metadata/audio neighbors; unresolved suggestions not playable automatically |
| Missing audio embedding | Rank using remaining channels; analysis retry in background |
| Public API outage | Use licensed local snapshot or omit channel; do not block radio |
| Model/artifact corrupt | Last validated compatible generation; alarm, quarantine, rollback |
| ANN results filtered away | Refill via bounded search or exact eligible subset; never remove access filters |
| Revoked/private candidate | Drop before display and playback; purge cache, suppress explanation |
| Insufficient catalog | Shorter list or relax soft artist cap; no inaccessible filler |
| Offline client | Use previously authorized local library/features and cached permitted results; no promise of fresh external discovery |
| New model weights unapproved | Disable channel; no production processing |
| Event replay/clock skew | Idempotent merge, bounded skew, recompute aggregate |
| User dislikes an autoplay track | Next recommendation excludes if hidden; do not infer strong negative from transport failure |

## 11. Product behavior and cross-feature integration

| Surface | Objective | Initial algorithm |
|---|---|---|
| Song radio | Coherent next-track flow | Seed content/public graph + short session + taste; diversity |
| Artist radio | Familiar and neighboring artists | Artist graph plus best eligible tracks; controllable artist proportion |
| Daily discovery | New relevant recordings | Long-term anchors, public graph/audio, novelty, artist caps |
| Rediscover / favorites mix | Intentional familiar listening | Decayed listening frequency, old likes, not seen recently |
| Playlist continuation | Preserve playlist identity | Seed clusters + last-track transition; exclude existing tracks |
| Related artists | Relevant artists rather than repeated songs | Public graph + aggregated diverse track features |
| New additions | Discover uploads with few or no plays | Metadata/audio taste match; balanced recency |
| Group listening | Shared, fair recommendations | Explicit group mode, per-participant authorized preference vectors, minimize worst-member dislike; never reveal individual history |

Search stays relevance-first; optional personalization is a bounded tie-breaker, not a replacement for exact title/artist matches. Discovery never substitutes a live recording for a selected studio cut. Resolve recommendations to exact recording/asset IDs with the same permission rules as ordinary playback. Keep requested-but-unavailable tracks in a separate “discover outside library” surface that can lead to Musicat's existing request workflow; never trigger downloads automatically. Lyrics, listening stats and playlists continue using their authoritative identities. Recommendations can explain artist/genre affinities without exposing provider lyrics or copyrighted text. Preserve user control over autoplay, queue and Listen Together membership.

## 12. Evaluation and testing plan

### Offline protocol

Use chronological global cutoffs for train/validation/test, with catalog availability and mapping snapshots as of each cutoff. Add user-last-session holdout and cold-item holdout (exclude interactions for entire recordings/families); use grouped splits to avoid leakage across aliases/versions and shared sessions. Public data snapshot must not contain events after evaluation cutoff. Report results on full eligible catalog when feasible; if negative sampling is necessary, fix and document sampling distribution and do not compare sampled with full-catalog metrics. For playlists, withhold ordered suffixes and randomly masked tracks as separate tasks. Exposure logs permit evaluation on shown candidates, but absence of exposure is not a known negative.

Benchmarks: popularity, artist popularity conditioned on seeds, metadata only, content only, public graph only, item-item BM25, ALS, LightFM, late fusion; optional LightGCN and SASRec. Compare same candidates/splits and perform leave-one-channel-out ablations. For each run report mapping coverage, number of users/items, sparsity, feature missingness, sample sizes, compute, hyperparameters, data and code versions, random seeds and confidence intervals (bootstrap by user rather than by interaction where appropriate).

| Metric | Why |
|---|---|
| Candidate Recall@100/500 | Determines retrieval ceiling |
| Recall@20, NDCG@20, MRR@10 | Ranking quality / early hits |
| Playlist R-precision, Recall@K, next-item MRR | Set vs sequence relevance |
| Catalog/artist coverage, popularity bucket exposure | Long-tail opportunity |
| Intra-list distance, unique artists, repeats | Diversity / redundancy |
| New-to-user discovery and saved discovery | Novelty with value, not randomness |
| Cold user/item and unmapped-item coverage | Launch relevance |
| Wrong recording, denied candidate, unavailable item rate | Correctness and security; zero unauthorized leakage |
| Latency p50/p95/p99, cache hit, fallback, model age | Reliability and operability |

Do not use RMSE as the sole gate for implicit ranking: it measures score error, not top-K discovery. A temporal hit may favor repeated favorites; evaluate novel recordings and artists separately. Report per-cohort metrics by interaction count, catalog coverage, genre/language and popularity buckets, not just pooled average. Blind qualitative assessment with paired recommendations for representative users/seeds; use diversity, relevance, surprise, exact-version suitability and flow ratings. Obtain permission before using personal histories. Initial manual set should include popular songs, obscure uploads, multilingual artists, covers/live/edit/remaster pairs, new users, eclectic playlists and permission-restricted tracks.

### Online protocol and launch gates

Small friends cohort: opt-in, within-user qualitative comparison and interleaved or randomized pair comparisons where feasible; avoid overclaiming statistically significant results from small samples. At scale use user-level A/B assignment, predeclared primary metric, power estimate and stable experiment duration. Primary outcome proposal: qualified intentional discovery listens or saves per eligible recommendation exposure; guardrails: explicit hides, early intentional skips, repetition, abandoned sessions, latency, unavailable tracks and permission leaks. Report novelty and long-tail coverage alongside satisfaction. Allocate a bounded exploration fraction (e.g. 5–10% of eligible discovery slots) with recorded selection probabilities; never explore blocked content. Avoid optimizing engagement at the expense of stated user preferences.

Suggested promotion gate: new channel produces measurable positive held-out NDCG/Recall or improves cold-start coverage without material quality/diversity regression; confidence interval and sample-size review, then opt-in shadow/canary tests. Proposed minimum ANN recall@100 ≥ 0.95 against exact retrieval within each access scope, and zero known unauthorized results, wrong-cut autoplay or stale authorization in tests. No promotion based solely on training loss. Instrument impressions before introducing learned ranker so future training does not mistake exposed items for natural taste. Validate serving model versions and result reproducibility. Roll back via registry pointer and feature flag, not emergency retraining.

Test cases before release: single-user all-unmapped catalog; empty profile; private recording revocation between retrieval and response and between response and play; deleted account restoration; missing source or malformed score; duplicate event and delayed offline event; manual skip vs buffering failure; all candidates same artist; long track and short clip; live/remaster vs studio; source timeout; ANN index version mismatch; new upload with no interaction; sparse vs dense permission scopes; model failover while serving; concurrent feedback and profile refresh. Test that private item ID, title, vector, inferred edge and reason are not returned by any unauthorized route, cache or logs.

## 13. Staged engineering handoff (no implementation now)

| Phase | Deliverables | Exit criteria |
|---|---|---|
| 0 — audit | Verify live recording/asset schema, ACLs, history fields, event privacy, catalog size and mapping coverage; pin upstream source/weights and create license register | Access model and data/weight rights approved; known gaps documented |
| 1 — launch without ML | Event contract, metadata/artist graph candidates, profile anchors, radio/discovery/continuation ranker, explicit feedback, deterministic fallback | Works with zero/one user, no network dependence in request, zero leakage and exact assets |
| 2 — public bootstrap | Licensed public aggregate import, mapping QA, graph snapshots; optional public ALS fold-in experiment | Coverage and cold-start uplift vs Phase 1; deletion/reconciliation process |
| 3 — audio | Licensed extractor benchmark, scoped background jobs, model-versioned embeddings and exact/ANN comparison | Human-neighbor quality, cost/throughput, recall, privacy gates; approved weights |
| 4 — first-party CF | Sparse co-occurrence/BM25, Implicit ALS, LightFM experiment, versioned model serving | Demonstrated uplift over strongest hybrid baseline, enough cross-user overlap |
| 5 — learned ranking/sequence | Exposure-aware ranker, session/playlist models, exploration and experiments | Incremental measured uplift; monitored bias/diversity, canary and rollback |
| 6 — scaling | Separate vector or distributed training services only on bottleneck evidence | Measured capacity at projected QPS/data size, disaster recovery and cost review |

Phases 2 and 3 can proceed in either order; licensing or mapping may determine which is viable. Do not tie product launch to either. Suggested initial deliverable after this research is an offline benchmark and architecture decision record, not a production migration. Ownership: catalog/identity owns mapping and asset resolution; security owns scope and deletion; data/ML owns features/training/registry; API owns serving policy; player owns audible events and queue; product owns explanation and feedback. Exact roles and rollout timing are open.

Observability: structured aggregates for per-source candidate yield/timeout, mapping/embedding coverage, score and popularity distributions, cold-start cohort size, job queue depth/age, inference time, materialization staleness, ACL rejects, p95/p99, exposure-to-qualified-listen and save rate. Use access-controlled traces with opaque request IDs and no private titles. Alert on zero-candidate spikes, version mismatches, stale models, permission failures and sudden ranking drift. Record run manifests for reproducibility. Feature flags should disable each generator independently; fallback stays available.

## 14. Licensing and risk register

The following is engineering due diligence, not legal advice. Verify exact release/checkpoint license, dependencies, dataset terms, provider API terms, privacy rules and commercial plans with appropriate review before any production use. Code licensing, dataset licensing, model weights, audio/content processing rights and output redistribution are separate gates.

| Component | Verified repository/data statement | Production disposition |
|---|---|---|
| ListenBrainz server | GPLv2 or later notice (S1/S4) | Architecture reference; review if incorporating/distributing code |
| Troi | GPLv2 license text (S7) | Reference; review file-specific notices before use |
| ListenBrainz public dumps | CC0 (S5) | Strong candidate; privacy and attribution/support policies still apply |
| MusicBrainz data | Core CC0, supplementary CC BY-NC-SA 3.0; JSON/canonical dumps listed CC0 (S5/S6) | Track field-level provenance; use cleared datasets only |
| LightFM | Apache-2.0 (S8) | Candidate; retain notices, review dependencies |
| Implicit | MIT (S9/S10) | Candidate; retain notices |
| RecBole | MIT (S11/S12) | Experimental candidate; dataset terms separate |
| Essentia | AGPLv3 (S14) | License/commercial agreement gate; review hosted modifications/source obligations |
| MTG pretrained models in Essentia catalog | CC BY-NC-SA 4.0, proprietary license offered (S15) | Do not assume commercially deployable; secure rights or replace |
| Original musicnn | ISC code (S17) | Check each bundled or downloaded weight and dataset, dependency compatibility |
| LAION CLAP | CC0 repository (S19) | Check exact model artifact and upstream data rights; not preapproved |
| pgvector | Postgres extension; verify exact release license and dependencies | Benchmark candidate; release-specific licensing check pending |

Additional risks: popularity bias/public-data mismatch (mitigate stratified evaluation), sparse data (hybrid fallback), external identifier errors (confidence and exact resolution), overfitting tiny cohort (simple baselines and holdouts), licensing changes (registry and artifact approval), inference cost (sample windows, batch and prioritize), public-data deletions (full reconciliation), private feature leakage (scope isolation), model stale/corrupt (atomic snapshots and rollback), group attribution errors (provenance). No claim is made that legal clearance is complete.

## 15. Source ledger and reproducibility

All links below were inspected in this research session unless explicitly labeled as a follow-up. Branch URLs are mutable; the web source did not consistently expose commit IDs. The descriptions identify concrete symbols or sections for future commit-pinned review. No upstream software was executed and no Musicat code was changed.

| ID | Source and inspected evidence |
|---|---|
| S1 | [ListenBrainz train_models.py](https://raw.githubusercontent.com/metabrainz/listenbrainz-server/master/listenbrainz_spark/recommendations/recording/train_models.py) — `preprocess_data`, `train_models`, `get_models`, `save_model`; implicit ALS, RMSE, model persistence. [Repository/license](https://github.com/metabrainz/listenbrainz-server/) |
| S2 | [ListenBrainz recommend.py](https://raw.githubusercontent.com/metabrainz/listenbrainz-server/master/listenbrainz_spark/recommendations/recording/recommend.py) — `main`, `get_raw_recommendations`, `generate_recommendations`, `process_recommendations`, `create_messages` |
| S3 | [ListenBrainz artist.py](https://github.com/metabrainz/listenbrainz-server/blob/master/listenbrainz_spark/similarity/artist.py) — `build_sessioned_index`, `main`; session SQL and contribution cap |
| S4 | [ListenBrainz CF README](https://github.com/metabrainz/listenbrainz-server/tree/master/listenbrainz_spark/recommendations) (older workflow), [recommendation API](https://listenbrainz.readthedocs.io/en/latest/users/api/recommendation.html), [architecture documentation index](https://listenbrainz.readthedocs.io/en/latest/) |
| S5 | [MetaBrainz dump licenses](https://metabrainz.org/datasets/postgres-dumps), [ListenBrainz dumps](https://listenbrainz.readthedocs.io/en/latest/users/listenbrainz-dumps.html) — formats, incremental deletion warning |
| S6 | [MetaBrainz derived datasets](https://metabrainz.org/datasets/derived-dumps), [update intervals](https://listenbrainz.readthedocs.io/en/latest/general/data-update-intervals.html) |
| S7 | [Troi filters.py](https://raw.githubusercontent.com/metabrainz/troi-recommendation-playground/main/troi/filters.py), [core.py](https://raw.githubusercontent.com/metabrainz/troi-recommendation-playground/main/troi/core.py), [README](https://github.com/metabrainz/troi-recommendation-playground), [LICENSE](https://raw.githubusercontent.com/metabrainz/troi-recommendation-playground/main/LICENSE) |
| S8 | [LightFM lightfm.py](https://github.com/lyst/lightfm/blob/master/lightfm/lightfm.py), [repository and license](https://github.com/lyst/lightfm) — feature representation, loss dispatch/interface |
| S9 | [Implicit cpu/als.py](https://github.com/benfred/implicit/blob/main/implicit/cpu/als.py), [ALS factory](https://github.com/benfred/implicit/blob/main/implicit/als.py), [MIT license](https://github.com/benfred/implicit/blob/main/LICENSE) — alternating solves, `recalculate_user`, `partial_fit_users/items` |
| S10 | [Implicit nearest_neighbours.py](https://github.com/benfred/implicit/blob/main/implicit/nearest_neighbours.py), [README](https://github.com/benfred/implicit/blob/main/README.md) — BM25/TF-IDF and model options |
| S11 | [RecBole SASRec](https://github.com/RUCAIBox/RecBole/blob/master/recbole/model/sequential_recommender/sasrec.py) — `forward`, `calculate_loss`, `full_sort_predict` |
| S12 | [RecBole LightGCN](https://github.com/RUCAIBox/RecBole/blob/master/recbole/model/general_recommender/lightgcn.py), [repository/license](https://github.com/RUCAIBox/RecBole) — graph propagation, MIT |
| S13 | [Essentia TensorflowPredictMusiCNN](https://github.com/MTG/essentia/blob/master/src/algorithms/machinelearning/tensorflowpredictmusicnn.cpp) — streaming graph and standard wrapper |
| S14 | [Essentia repository](https://github.com/MTG/essentia) — AGPL and audio descriptors |
| S15 | [Essentia models](https://essentia.upf.edu/models.html) — model metadata, weights and noncommercial/proprietary terms |
| S16 | [musicnn extractor.py](https://github.com/jordipons/musicnn/blob/master/musicnn/extractor.py) — `extractor`, preprocessing, features and taggram |
| S17 | [musicnn repository](https://github.com/jordipons/musicnn) — ISC and pretrained model descriptions |
| S18 | [LAION CLAP hook.py](https://github.com/LAION-AI/CLAP/blob/main/src/laion_clap/hook.py) — audio/text inference, padding/cropping |
| S19 | [LAION CLAP repository](https://github.com/LAION-AI/CLAP), [LICENSE](https://github.com/LAION-AI/CLAP/blob/main/LICENSE) |
| S20 | [pgvector README](https://github.com/pgvector/pgvector) — exact/HNSW/IVFFlat, filtering, iterative scans |

**Further reading / not code-audited in this pass:** Hu, Koren & Volinsky (2008), *Collaborative Filtering for Implicit Feedback Datasets*; Rendle et al. (2009), *BPR*; Weston et al. (2011), WARP; Kula (2015), *Metadata Embeddings for User and Item Cold-start Recommendations*; Kang & McAuley (2018), *Self-Attentive Sequential Recommendation*; He et al. (2020), *LightGCN*; Pons & Serra (2019), *musicnn*; FAISS/Qdrant internals; Spotify Million Playlist Dataset challenge baselines; model-specific MERT/Discogs-EffNet implementations. These are proposed follow-up investigations, not additional verified implementation claims.

## 16. Open decisions and limitations

- Actual Musicat schema, branch state, catalog composition, MBID coverage, listening event completeness, users, throughput, costs and product permissions were not independently inspected; the engineering notes are the only project-specific snapshot used. All thresholds and weights are proposals. No actual accuracy or performance numbers were produced.
- Static source checks covered all six requested projects and Troi/CLAP, but not every module, test, native kernel or current production deployment. ListenBrainz dataframe/discovery file fetches failed; older candidate-set docs conflict with the inspected entry point. Troi patch directories were not fully inspected. Pin revisions, audit Cython/native routines and test actual versions before adoption.
- Decide whether Musicat permits external non-playable discovery at all, whether private processing may occur locally or server-side, what opt-in is required for training, and whether commercialization is planned. Default to restrictive permissions and no external disclosure until these decisions are explicit.
- Obtain exact audio-model/checkpoint approvals, data processing and API terms. No pretrained model is recommended for immediate production without approval. Determine whether public graph data availability and licensed mapped coverage justify public pretraining.
- Choose model and storage versions only after a local benchmark. The proposed hybrid pipeline is independent of any single database or recommender package. Current stack is a pragmatic initial serving candidate, not a requirement.
- Coordinate with the separate recording identity, local-first sync and audio playback research. The recommender must consume their eventual versioned contracts rather than invent independent identity, ACL or playback systems.

**Final recommendation:** make Musicat excellent at seed-driven, library-aware discovery from day one. Establish correct identity and behavioral data first; add public community signals and licensed audio features to solve sparse-user and new-item problems; only then activate collaborative and learned models as evidence warrants. Keep every component measurable, replaceable, permission-aware and capable of failing independently.
