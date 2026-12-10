# 0004. Engine for searching Musicat's own library

Status: Proposed. No engine is chosen. Recorded December 7, 2026.

## Context

The long-term proposal names Meilisearch or Typesense as a dedicated search engine. The earlier
research handoff proposed PostgreSQL first. Neither rests on a measurement.

Measured December 7, 2026, by read-only counts on production
([progress log](../research/architecture-review-progress.md#verified-and-how)): the library is
340 tracks, all shared, 128 album artists, 4 accounts, no CJK metadata, no ISRCs. Read from code: no server-side search exists. Both clients download
the listing and match it in memory.

## Options

| Option | For | Against |
|---|---|---|
| A. In the client, over the listing it already holds | No round trip, works offline, no new service, access already enforced when the listing is read | Each client implements matching; the listing grows with the library; today's native matcher cannot match across fields |
| B. PostgreSQL (`pg_trgm`, `unaccent`, `tsvector`) | Transactional with the data, row-level security applies unchanged, no new service | A round trip per keystroke; ranking is hand-built; CJK needs an extension such as `pgroonga` |
| C. Meilisearch | Typo tolerance, prefix search and ordered ranking rules out of the box | A second service to host, secure and keep in step; access rules re-expressed as tenant tokens |
| D. Typesense | As C, with explicit typo and ranking controls | As C; no Windows build for local development |

## What is assumed, not known

- That a dedicated engine ranks noticeably better than a well-built in-client or Postgres search
  on music metadata.
- That the library will grow far enough for the engines' speed to matter.
- That synchronisation and a second access-control surface are cheap enough to carry.

The working expectation, to be tested and not treated as a finding: at a few hundred to a few
thousand tracks, A or B will match C and D on speed and cost less to run, and the open question
is ranking quality and at what library size the answer changes.

## How it will be decided

By the benchmark in
[docs/research/search/benchmark-methodology.md](../research/search/benchmark-methodology.md),
with its decision rule fixed before the first run. This record is then replaced by an accepted
one that cites the results.

Added December 7, 2026, at the owner's request. This record is **gate A** of four separate
decision gates ([roadmap](../research/architecture-review-roadmap.md#decision-gates)). Besides the frozen results, it needs
the [label audit and human-reviewed final set](../research/search/validation-plan.md) (sections
1–2), read with the [limitations](../research/search/limitations.md). It is decided per
placement: the best choice if the catalogue is searched on the client, and the best if on the
server. Which placement applies is gate B ([0008](0008-catalogue-sync-and-local-cache.md)).
Gate A does not wait for gate B, recording identity ([0009](0009-recording-identity.md)) or
federated search ([0005](0005-unified-search-across-providers.md)). The frozen decision rule is
unchanged.

Not yet decided: how that rule yields a choice for each placement. Rule 4 orders every candidate
in one line, client and server together, and requires the +0.05 margin over "the best simpler
candidate". Read literally, a client candidate at 0.90 NDCG@10 beats PostgreSQL at 0.88, and
the rule names no server choice. Applying it to the server candidates alone would be an
amendment. Any such reading is recorded in the
[freeze record](../research/search/benchmark-freeze.md#amendments), with when it was made
relative to the results, before this record is accepted.

## Constraints on any outcome

- Results carry upload UUIDs ([0002](0002-r2-media-and-exact-recording-playback.md)).
- A listener is never shown a private upload, with no privileged bypass.
- Postgres remains authoritative ([0001](0001-supabase-postgres-system-of-record.md)).
- Private-upload metadata is not sent to a third-party service without explicit opt-in.
