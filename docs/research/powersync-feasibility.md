# PowerSync native-integration feasibility (gate B)

December 7, 2026. Owner direction: PowerSync stays a candidate for gate B
([0008](../decisions/0008-catalogue-sync-and-local-cache.md)) until native integration is shown
feasible or not. This records what is known so far. Nothing was installed, built or run.

## Sources

Read December 7, 2026: the Rust SDK reference (docs.powersync.com/client-sdks/reference/rust),
the supported-platforms page (docs.powersync.com/resources/supported-platforms), the `powersync`
crate's `Cargo.toml` (docs.rs, version 0.2.1), and the GitHub pages of
`powersync-ja/powersync-sqlite-core` and `powersync-ja/powersync-service`. Labels: **reported**
(their documentation), **read from code** (a manifest), **inferred**.

## Findings

| Question | Answer | Label |
|---|---|---|
| Is there a Rust client? | Yes, crate `powersync`, version 0.2.1. The docs page calls it "beta", "production-ready for tested use cases", with stable APIs. The crate's own description still says "Experimental PowerSync SDK for Rust applications". Older crate pages (0.0.x) called it pre-alpha. | Reported |
| Platforms | "Supports all `std` Rust targets, but is currently only tested on Linux." Musicat's client ships on Windows first. | Reported |
| SQLite binding | `rusqlite = 0.39` (optional, default on, feature `load_extension`). The core extension is linked statically (`powersync_core = 0.5.4`, feature `static`). | Read from code |
| Fit with Sonora | Sonora uses `rusqlite 0.43` with the `bundled` feature (`libsqlite3-sys 0.40`). Each `rusqlite` pins its own `libsqlite3-sys`, which declares `links = "sqlite3"`, and Cargo allows only one such crate per build. **With its default features, the SDK cannot be built into Sonora today.** Without the `rusqlite` feature, the remaining route is the crate's own connection abstraction or its `ffi` feature, and whether that works over Sonora's `rusqlite 0.43` pool is unknown. | Inferred from the manifests and Cargo's `links` rule; not tried |
| Authentication | An `Authenticator` whose `resolve_credentials` returns a JWT. Generic, so a Supabase access token should fit. The page does not mention Supabase Auth for this. | Reported |
| Writes | Through an uploader the app writes itself, e.g. to "your existing API, Supabase". Musicat's catalogue would stay read-only on the client. | Reported |
| Sync model | Sync Streams, subscribed per client, 24-hour default TTL. | Reported |
| FTS5 on synced tables | Not stated. | Open |
| Licences | SDK `Apache-2.0` (manifest). Core extension and service: GitHub shows `Apache-2.0`. The LICENSE files were not opened. | Read from code / reported |
| Service | Self-hostable via a public Docker image. Running it would be new infrastructure next to Postgres (it reads Postgres logical replication). | Reported |

## Status

**Not yet shown feasible.** Two checks decide it, in order:

1. **Dependency alignment.** A throwaway crate outside the repository that depends on `powersync`
   with default features off, beside `rusqlite 0.43` bundled, built on Windows. Does it resolve
   and build, and can the SDK use connections from Sonora's pool? This needs a cargo build, so it
   waits until the search benchmark has finished.
2. **FTS5 and revocation.** Only if step 1 passes: whether an FTS5 table can be kept over synced
   rows, and how a stream removes rows when the account loses access.

If step 1 fails and no upstream release aligns `rusqlite`, PowerSync drops out of gate B and the
custom typed cursor remains the candidate. Gate B's must-have evidence is unchanged either way.

This is the first part of record 0008's PowerSync packaging and licence check (S0), and it is
read alongside it. The comparison candidate is 0008's purpose-built projection (D-proj).

## Owner direction, December 7

- PowerSync stays a gate B candidate.
- The isolated Windows packaging and SQLite compatibility experiment runs after the benchmark,
  outside the repository.
- **No downgrade of Sonora's dependencies and no fragile workaround** to make it fit: no second
  SQLite copy loaded beside Sonora's, no patched or forked `rusqlite`, no `[patch]` overrides in
  Sonora's workspace. If the SDK cannot use Sonora's SQLite as it is, that is recorded as a
  failed check, not engineered around.
- The comparison with the purpose-built projection (record 0008's D-proj) uses the same fixture,
  correctness oracle and measurements for both, and reports both whichever way it goes.
