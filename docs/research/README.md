# Musicat research index

Read the relevant documents before planning or implementation. These are dated research snapshots and reported experiments, not automatically current production facts.

| Document | Scope |
|---|---|
| [Engineering notes](engineering-notes.md) | Backend, playback, architecture references, backups and release gates |
| [Cross-session checkpoints](session-checkpoints.md) | Native migration, CI/CD, later lyrics fixes, cloud requests and rollout |
| [Product roadmap](product-roadmap.md) | Historical UX ideas, 65-track pilot, proposed priorities |
| [Lyrics product plan](lyrics/product-plan.md) | Resolver contract, matching, UX, privacy and benchmark criteria |
| [Lyrics prototype handoff](lyrics/prototype-handoff.md) | Local commits, worker and TTML tests, eight-track benchmark |
| [Provider integrations](lyrics/provider-integrations.md) | Provider APIs, source references, formats and research gaps |
| [Unified search research](search/unified-search.md) | Open-source references, search representation, ranking, federated execution and acceptance plan |
| [Search benchmark methodology](search/benchmark-methodology.md) | Measured library facts and the design for comparing in-client, PostgreSQL, Meilisearch and Typesense search |

Current state is in [ARCHITECTURE.md](../ARCHITECTURE.md), the order of work in [ROADMAP.md](../ROADMAP.md), what has been done in [PROGRESS.md](../PROGRESS.md) and technology choices in [decisions/](../decisions/README.md).

When snapshots disagree, inspect current code and deployment evidence. Preserve earlier results with dates and append newer findings rather than silently replacing history. Verify API and licensing claims before use; distinguish source-code availability from content rights. Keep credentials and private metadata out of documentation.
