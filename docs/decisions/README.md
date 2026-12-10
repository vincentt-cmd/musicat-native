# Architecture decision records

One file per technology choice: what was chosen, what else was considered and what evidence the
choice rests on. A record is short and is never rewritten once accepted. A later decision gets a
new record that names the one it supersedes.

| Status | Meaning |
|---|---|
| Accepted | In force. Code and plans follow it. |
| Adopted, evidence owed | Work already follows it, but the comparison it should rest on was never run. |
| Proposed | Under evaluation. Do not build on it as if it were decided. |
| Deferred | No decision until the named trigger occurs. |
| Superseded | Replaced by the record it names. |

| # | Decision | Status |
|---|---|---|
| [0001](0001-supabase-postgres-system-of-record.md) | Supabase Auth and PostgreSQL are the system of record | Accepted |
| [0002](0002-r2-media-and-exact-recording-playback.md) | Media on Cloudflare R2, played by stable upload ID | Accepted |
| [0003](0003-native-client-on-sonora.md) | The desktop client is built on Sonora (Rust and GPUI) | Adopted, evidence owed |
| [0004](0004-library-search-engine.md) | Engine for searching Musicat's own library | Proposed |
| [0005](0005-unified-search-across-providers.md) | One progressive search across Musicat and external providers | Proposed |
| [0006](0006-backend-runtime.md) | Backend runtime: Supabase Edge Functions or a Fastify service | Deferred |
| [0007](0007-background-workers.md) | Background workers backed by PostgreSQL | Queue accepted; worker host deferred |
| [0008](0008-catalogue-sync-and-local-cache.md) | What clients hold locally, and how it stays in sync | Proposed |
| [0009](0009-recording-identity.md) | What makes two rows the same recording | Proposed |

Records 0004, 0008, 0009 and 0005 are the four search and data decision gates (A–D). Each is
decided on its own evidence; see [the roadmap](../research/architecture-review-roadmap.md#decision-gates).

The December 7 long-term research and how it maps onto these records are in
[research/architecture-reconciliation.md](../research/architecture-reconciliation.md). It
changes no record's status. A direction it proposes becomes in force only through a new record.

Each record separates what was **measured**, what was **read from code** and what is **assumed**.
A number without a date and a source is an assumption.
