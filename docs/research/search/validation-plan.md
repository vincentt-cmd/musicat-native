# Library search: supplementary validation plan

Status: **planned**, December 7, 2026. This phase runs **after** the frozen benchmark
([methodology](benchmark-methodology.md), [freeze](benchmark-freeze.md)) has finished its
default and tuned runs. It does not change the frozen corpus, queries, labels, metrics or decision
rule. Its job is to test whether the frozen results can be trusted. It answers three questions:

1. Do the automatic labels or the shared normaliser favour one candidate, especially A1?
2. Do the rankings hold on queries and judgements made by a person?
3. Can each design tell genuinely different recordings of one song apart?

Its findings are reported next to the frozen results, never merged into them. If they
contradict the frozen results, that is a finding to report, not a reason to re-tune.

## 1. Audit of the automatic labels

### 1.1 Where the label rules and the candidates share assumptions

These couplings come from reading `make_queries.py`, `textnorm.py` and the harness. They are
known before any audit result.

| # | Coupling | Who it can favour | Categories affected |
|---|---|---|---|
| C1 | Generated typos: one edit in words of 5 or more letters, sometimes two in words of 9 or more. A1's typo budget uses exactly those thresholds. | A1 and Meilisearch (A1 copies Meilisearch's defaults) | typo1, typo2, typo_public |
| C2 | Grades 1 and 3 depend on `textnorm.version_words` (a fixed word list inside brackets or after a dash). A1 ranks by the same rule (`title_names_version`). Tuned configs get it as `version_marked`. Default configs do not. | A1 and every tuned config, over the defaults | version, version_plain, title_only, ambiguous; the wrong-cut metric |
| C3 | Query text is generated already folded by textnorm: lowercase, accents stripped, `$`→s and `!`→i inside words, apostrophes dropped, punctuation split. | A1 and tuned configs; raw-field defaults pay for any rule they lack (PostgreSQL's `simple` config does not unaccent) | accent, exact, keystroke |
| C4 | Song identity in labels is `plain(base_title)` + `primary_artist`. Duplicates that differ only in typography share grade 3, and only textnorm-equivalent folding finds them all. | A1, tuned configs | recall@10 everywhere |
| C5 | Keystroke prefixes are `title artist` in that order, typed word by word. A1 gives the last word a prefix match. | Any engine with last-word prefix (A1, Meili, Typesense, tuned FTS5/PG/Tantivy) | keystroke |
| C6 | The A1 design was written after the label rules were designed, by the same author. It was not tuned on queries, but its choices reflect the same idea of a correct answer. | A1 | all |

C6 cannot be measured away. Only an independent query set (section 2) addresses it.

### 1.2 Sensitivity re-scoring (automatic, no new labels)

Re-score the frozen raw records under alternative label rules and see whether the ordering of
candidates changes. The frozen numbers stay the official ones. These rows are labelled
"sensitivity".

| Variant | Change | Tests |
|---|---|---|
| L-any-cut | Every grade-1 row becomes grade 3: all cuts of a song count as correct | Is A1's lead only version discrimination? (C2) |
| L-strict | Grade 3 only for the target id and rows whose raw title and artist equal it after lowercasing; other duplicates grade 1 | Does textnorm-style identity inflate recall? (C4) |
| L-no-fold-cats | Drop accent, and drop any query whose text differs from the raw lowercased name only by textnorm rules (`$`, `!`, apostrophes, joined forms) | C3 |
| L-typo-off-grid | Regenerate the typo queries with a different, published edit model (edits in any word of 3 or more letters, up to 2 edits in words of 6 or more, keyboard-adjacent substitutions), with a new seed, labels unchanged | C1 |
| Defaults vs tuned | Compare A1 only with **tuned** configs, which receive the same normaliser output and version flag | C2/C3 as a fairness check |

Result: per variant, NDCG@10 per candidate at T2, and whether the margins the decision rule uses
(+0.05) still hold. A lead that disappears under one variant is reported as conditional on that
assumption.

### 1.3 Disagreement review

For T2 held-out queries, list those where A1's top-1 differs from the best other candidate's
top-1. Draw a fixed-seed sample of 60, plus every query where all candidates score 0. These go to
the human review in section 2, mixed in blind.

## 2. Human-reviewed query set

A separate set, never used to tune anything, kept beside the frozen set.

### 2.1 Queries

- **Written before looking at any engine output**, by the owner (who knows the library and how
  they search), with no access to the results files: about 100 queries as they would type them
  into Musicat. Encouraged: misspellings they actually make, partial titles, lyrics-like
  fragments, artist-only queries, "song live", album names, non-English titles they own.
- **Plus about 60 disagreement queries** from 1.3, and 20 from a fixed-seed random sample of
  the frozen held-out set, to calibrate the automatic labels against human ones.
- Claude does not write the owner's queries. If a second person is available, they write a
  further 50 independently.

### 2.2 Judgements

- **Pooling.** For each query, take the union of top-10 results from every candidate's best
  configuration at T2, deduplicate, shuffle with a fixed seed and hide which engine returned
  what.
- **Grades.** 3 is exactly what I meant, 2 is the right song in another cut I would accept, 1 is
  related (same artist or album), 0 is wrong. Reviewers may also mark "I can't tell".
- **Tool (built December 7).** `musicat-search-bench/scripts/review/`, local and offline, with no
  network requests:
  - `enter-queries.html`: the owner writes queries and seals them into a file with a SHA-256,
    recorded here before any engine runs;
  - `pool.py`: pools and blinds the results, and writes the page and a separate key;
  - the generated `review.html`: keyboard grading (`3 2 1 0 ?`, auto-advance, `Shift+0` grades
    the rest 0), identical rows grouped so they need one grade, autosave, export and resume;
  - `score.py`: scores the grades.

  Tested end to end with fake queries and grades. Query files, pages, keys and grades contain
  library metadata and are git-ignored.
- **Final evaluation set.** The human queries are never used for tuning. About 30%, chosen by a
  hash of the query text, are **sealed**: graded with the rest but not scored until the final
  decision. If anything is changed after the first scoring, one untouched check remains.
- **Agreement.** Where two people grade, report Cohen's weighted kappa on a 40-query overlap.
  Where only the owner grades, say so.
- **Automatic vs human.** On the 20 calibration queries, report how often the automatic grade
  equals the human grade, and the confusion matrix.

### 2.3 Reporting

Aggregate NDCG alone is not enough. Both the frozen results and the human set are reported with
these, from the shared `stats.py`:

- **Per category** (frozen set) or **per source** (human set: owner's queries, calibration,
  disagreement): NDCG@10, top-1, acceptable-1 (human: rank 1 graded 3 or 2), MRR, zero-result
  rate and wrong-cut-first.
- **Paired 95% bootstrap intervals** (10,000 resamples, fixed seed) for NDCG@10 differences
  against the best candidate in the tier, and for every difference the decision rule uses.
- **Worst-case failures**: per candidate, the queries it fails (nothing found, wrong cut first,
  no correct row in the top 10, or rank 1 judged wrong) that other candidates get right, ordered
  by how many others got them right. These name real tracks, so the lists stay local. The docs
  report their counts and patterns and quote only public MusicBrainz rows.

The headline question is whether the candidate ordering and the +0.05 margins agree with the
frozen benchmark.

## 3. Recording-identity evaluation

The frozen corpus cannot test this: the canonical MusicBrainz dump has no duration, ISRC or
release-type data, and version detection there is a word list. Exact-recording playback and
stable upload IDs are product invariants, so identity gets its own evaluation.

### 3.1 Data

- **Source:** the full MusicBrainz database dump (CC0 core tables): `recording` (length,
  disambiguation comment), `isrc`, `track` and `medium`, `release` and `release_group` (primary
  and secondary types: album, single, live, compilation, remix), `artist_credit`, and
  recording–work links with their attributes (live, instrumental, partial, cover, karaoke).
  Pinned by dump date and SHA-256, downloaded into WSL, never committed.
- **Groups.** Works with at least 3 distinct recordings by the same artist credit. Each group
  should contain as many of these kinds as exist:

  | Kind | How it is identified (in order of trust) |
  |---|---|
  | Studio original | No live/instrumental attribute, release group of type album or single, earliest release |
  | Live | Work-link attribute "live", or release group secondary type Live |
  | Acoustic | Disambiguation or title says acoustic or unplugged |
  | Remaster | Same work, title or disambiguation says remaster(ed), and a different ISRC or length from the original |
  | Explicit / clean / edit | Disambiguation says clean, explicit, radio edit or edit. MusicBrainz has no explicit flag, so this kind is sparse and noisy, and is reported with its count |
  | Same recording, other release | The same recording id on several releases, as a positive pair |

- **Musicat's own library:** the T0 rows have duration, explicit, format and album, but no
  ISRC (checked in Phase 1). They are added as a second, small, real group. Any ISRC column
  in production is checked only by a read-only schema query, and only with permission.
- **Human check:** 100 group members, sampled with a fixed seed, are checked by a person against
  the MusicBrainz page (and audio where available) before any matcher runs. The measured error
  rate of the automatic kinds is reported.
- **Size:** about 2,000 groups, so about 8,000–10,000 recordings, inserted as extra rows into
  copies of the T1 and T2 corpora. The frozen files stay unchanged.

### 3.2 Tasks and metrics

1. **Identity matching** (dedupe and "is this the same recording?"). Given a reference track
   (title, artist, duration, ISRC when known, release), rank candidate rows. Matchers compared,
   from least to most information:
   - title and artist;
   - plus duration within ±2 s and within ±2%;
   - plus ISRC equality;
   - plus release and track position;
   - plus the version-word rule.

   **Metrics:** precision and recall of "same recording", and the wrong-recording merge rate,
   whose target is **0** in validation cases ([unified search](unified-search.md)).
2. **Version-aware search.** Queries "title", "title live", "title acoustic", "title
   remastered", "title clean", run against every candidate at its best configuration. Metrics:
   wrong cut first, top-1, and whether the requested cut is in the top 3.
3. **Playback invariant.** For every identity group, a play request by id must resolve to that
   exact recording id. This tests the data model, not the search engine. It is checked in the
   local stack only.

### 3.3 What this can and cannot show

It measures whether duration and ISRC are needed to keep cuts apart, and how much each
candidate's ranking confuses them. It cannot show how hand-tagged uploads behave. Uploads often
lack ISRCs and carry inconsistent titles. The T0 group is the only real-upload evidence, and it
is small.

### 3.4 Revision after the identity research (December 7, 2026)

The [recording-identity research](../recording-identity.md) separates terms that sections
3.1–3.3 treated as one. The vocabulary is defined in
[ADR 0009](../../decisions/0009-recording-identity.md). These changes apply to the evaluation
and take precedence over 3.1–3.2 where they differ:

- **Size:** about 500 groups, not 2,000, as section 4 already scopes it. More groups would not
  change a decision before the human check measures the label error.
- **Two-level labels.** Each pair is labelled at two levels: *same recording* (a remaster
  counts as the same recording) and *same audio version* (it does not). A remaster is
  therefore a positive pair at the first level and a negative pair at the second.
- **Two merge rates**, reported separately: wrong-recording merges (target 0) and
  wrong-version merges (reported, with its own target set by the owner). One rate would hide
  which failure a matcher makes.
- **ISRC is not proof on its own.** The matcher "ISRC equality only" is added as a negative
  control: remasters and regional releases sometimes share or swap ISRCs, so its
  wrong-version merges are counted.
- **Out of scope:** timeline compatibility (whether lyrics, timed comments or a Listen
  Together position can move between two audio versions). It needs audio alignment, which this
  evaluation does not do.

## 4. Order of work and scope

Sections 1–2 serve gate A (internal search, [0004](../../decisions/0004-library-search-engine.md)).
Section 3 serves gate C (recording identity, [0009](../../decisions/0009-recording-identity.md)).
The gates are decided separately ([roadmap](../architecture-review-roadmap.md#decision-gates)), so neither waits
for the other.

Gate A:

1. The frozen default and tuned runs finish, and are written up without a winner.
2. Sensitivity re-scoring (1.2): automatic, cheap, and aimed at the couplings that could reverse
   the ordering.
3. The owner writes and seals queries (any time; independent of 1–2). Then candidates run on
   them, and the owner grades the review page.
4. Gate A's proposal: the frozen results, sensitivity and the human set, with limitations.

Gate C, in parallel:

1. The MusicBrainz full dump, about 500 identity groups, and the human check of 100.
2. Matchers A–D (section 3.2, task 1). Then version-aware search (task 2) on gate A's finalists
   only, not on every candidate.

Not done unless a must-have result is close to a threshold: a second reviewer, the L-strict
variant beyond T2, identity groups beyond about 500, and the playback-invariant task (task 3).
Task 3 is already guaranteed by stable ids in the data model.
