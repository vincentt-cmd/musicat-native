# 0001. Supabase Auth and PostgreSQL are the system of record

Status: Accepted. Recorded December 7, 2026; the choice predates this record.

## Decision

Accounts, library metadata, likes, playlists, requests, lyrics choices and job queues live in
one Supabase project: Supabase Auth for identity and PostgreSQL 17 with row-level security for
data. Any index, cache or search engine is derived from it and can be rebuilt from it.

## Why

- Read from code: access to a track is one policy, `shared or is_owner()`, enforced by the
  database for every client. Desktop, the Tauri app and the native client all rely on it.
- Three clients already speak to this backend, and invites, Listen Together, requests and the
  inbox are built on its roles.
- Measured December 7, 2026: 340 tracks and 4 accounts, by read-only counts on production
  ([progress log](../research/architecture-review-progress.md#verified-and-how)), and a 1.5 MB
  tracks table, whose query and size definition were not recorded. Nothing about the load
  argues for a different store.

## Alternatives considered

- A self-hosted PostgreSQL with a separate auth service: more to operate, no benefit at this size.
- Moving metadata into a search engine as the primary store: rejected. Neither Meilisearch nor
  Typesense offers the transactions and row-level rules the library depends on.

## Consequences

- Privileged keys stay on the server. Clients use the publishable key and the account's token.
- A search engine added later ([0004](0004-library-search-engine.md)) must be kept in step with
  Postgres and must enforce the same access rule by its own means.
