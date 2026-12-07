# Federated provider search: benchmark design

Status: **design draft**, December 7, 2026. Not frozen and not run. It is frozen in its own
commit before its first run, the same way as the library benchmark.

## Why it is separate

Internal library search and federated provider search are different problems, so they are judged
separately.

| | Library search | Federated provider search |
|---|---|---|
| Data | Musicat's own catalogue, which Musicat controls and can index | Other services' catalogues, reached through their APIs, never copied wholesale |
| Bottleneck | Index structure, ranking, sync and scale | Network latency, provider failures, rate limits, merging |
| Correctness | Find the right recording | Show the fastest useful answer, never merge different recordings, survive any provider failing |
| Decided by | [ADR 0004](../../decisions/0004-library-search-engine.md) | [ADR 0005](../../decisions/0005-unified-search-across-providers.md) |

A good library engine does not settle federated search, and the reverse is also true. Library
search is one input to the federated layer, the fastest and most trusted one.

## Starting point

[Multi-provider search](multi-provider-search.md) recommends option A: aggregate inside the
Musicat provider, so ids stay Musicat's. It recommends against cross-account fan-out with
routing rework. Sonora already has a 250 ms debounce, cancellation on query change (DropGuard),
partial results kept when a search is cancelled, and fit/score ranking (`crates/state/src/search.rs`).
The current product rule, agreed with the owner on December 7, is "Musicat first, external
sources in labelled sections". This benchmark tests that machinery as built, plus the minimal changes the research
named. It does not test a rebuild.

## Harness

- **Mock providers.** A local HTTP server per provider, scriptable per request:
  - latency from a distribution (log-normal; parameters per provider class: fast, typical and slow);
  - failure modes: timeout (no answer), 5xx, 429 with Retry-After, slow drip, malformed JSON, empty
    results, a partial page then a hang;
  - result sets drawn from the recording-identity groups ([validation plan](validation-plan.md)
    section 3), so that the same recordings appear under several providers with different ids,
    titles and durations, plus some genuinely different cuts.
- **Driver.** Replays keystroke traces at human typing speed (measured inter-key intervals,
  150–350 ms) into the aggregation layer, in two forms: Sonora's `state::Search`, driven headless
  in a test, and the backend aggregator, if option A places it server-side.
- **Real providers.** A small, rate-limited latency sample of real provider APIs, used only to set
  the mock distributions, and only with the owner's approval and within each provider's terms.
  No scraping, and no unofficial endpoints (see [SoundCloud branch review](../soundcloud-branch.md)).

## Scenarios and metrics

| Area | Scenario | Metric (proposed target, to be frozen) |
|---|---|---|
| Progressive results | 1 to 6 providers with mixed latency | Time to first visible result (≤150 ms when Musicat's library answers); time to complete; number of rank changes in the visible top 5 after first paint (layout stability) |
| Concurrency | Providers queried in parallel vs sequentially | Completion ≈ slowest provider within its budget, not the sum |
| Cancellation | Query changes mid-flight; rapid typing | Zero results from a superseded query ever shown; outstanding requests aborted (counted at the mock); salvaged partials only for the current query |
| Timeouts | One provider never answers | Others shown on time; the slow provider dropped at its budget (3–5 s, per the research); a visible "unavailable" state, not an endless spinner |
| Failure isolation | 5xx, 429, malformed or slow drip from one provider | No effect on the other sections' latency or content; backoff honoured on 429; no retry storm |
| Ranking | Musicat section vs external sections, and within each | NDCG@10 within each section on labelled queries; Musicat results never pushed below external ones (product rule) |
| Deduplication | The same recording from 2+ providers | Duplicate rate shown, and the **wrong-recording merge rate, target 0**. Identity rules come from the identity evaluation (duration, ISRC, version words) |
| Resource use | 32 keystrokes per query, 6 providers | Requests per query (with debounce), bytes, client CPU |
| Rate limits | Sustained typing across many queries | No provider limit exceeded under the expected per-user rate |

## Variants

- Debounce 100, 150 and 250 ms (today's is 250).
- Per-provider budget 2, 3 and 5 s.
- Merge strategies: sections only (today's product rule) vs a best-of-each interleave (a
  measured alternative, not a proposal to change the rule).
- Client-side vs backend-side aggregation (option A has both).

## Dependencies

1. The recording-identity groups and matcher results (validation plan section 3), for dedupe.
2. The library-search decision (ADR 0004), because the Musicat section's latency is an input.
3. The owner's approval of which real providers may be sampled for latency.
