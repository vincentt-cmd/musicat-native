# Concurrent multi-provider search: what Sonora already has

December 7, 2026. Read from code at `musicat-welcome` (`f1bf42a4`). Nothing was built or run for
this note. Line numbers refer to that commit.

## The constraint that decides the design

**Sonora keeps one streaming account live at a time.** `Session` holds a list of providers and
one `active` index, with one `client`, `playback` and `features` beside a parallel set for local
files (`crates/state/src/session.rs:147-187`). `switch()` (618) releases the old account before
signing the new one in, and `release()` (1387) emits `SignedOut`. There is no accessor for every
signed-in account's client. `client_of(Shelf)` (377) chooses between the two shelves, Streaming
and Local, and nothing more.

Identity follows from that. `TrackId::Provider(String)` (`crates/music/src/track_id.rs:13-20`)
carries no provider, and `provider_for` (`session.rs:731`) maps every provider id to the
**active** provider. Playback picks one of two engines by shelf
(`crates/state/src/playback.rs:1544`, `3926-3936`).

So a search that asks YouTube Music while Musicat is the active account would return hits that
are **sent to Musicat's client when played**. Making them play requires a provider on every id
and routing for play, open album, open artist, library, history, pins and lyrics. That is the
expensive part, and it reaches deep into upstream code.

## What already exists and should be reused

| Capability | Where |
|---|---|
| Debounce (250 ms), cancellation when the query changes | `crates/state/src/search.rs:19`, `500`, `548-557` |
| Progressive partial results from one provider | `MusicApi::search_with_preview` and `SearchPart` (`crates/music/src/lib.rs:506`, `models.rs:703`); applied in `search.rs:559-583` |
| A failed part keeps what was shown before | `salvaged` (`search.rs:598-623`) |
| One scorer across title, artist and album, any word order | `fit` and `score` (`search.rs:1379-1426`) |
| Concurrent fan-out with early results and abort on drop | `logic::lyrics::gather` (`crates/logic/src/lyrics.rs:112-167`), a `JoinSet` sending each answer down a channel |
| Failure classification | `music::trouble` (offline, timed out, busy, blocked) and `music::Throttled` |
| A per-card source mark | `Card::mark(icon, label)` (`crates/ui/src/card.rs:316`); only local files use it today |

## Two ways to get there

**A. Aggregate inside the Musicat provider (recommended).** Musicat's backend, or the Musicat
crate itself, asks the outside catalogues and returns their results as Musicat hits. The crate
overrides `search_with_preview` (Spotify already does, `crates/spotify/src/client.rs:259`) and
sends the merged list as each source answers. Ids stay Musicat's, so playback, library, history
and pins keep working unchanged.

- Changes: about 100 to 150 lines in `crates/musicat`, an optional source on `Track` for the
  label, and a `Card::mark` beside the local mark (about 20 lines and one Fluent key).
- Untouched: `Session`, `Playback`, `state::Search`'s ranking.
- Rules respected: a provider never depends on another provider. Musicat must fetch YouTube
  Music or SoundCloud itself, or through its backend. It cannot import the `youtube` crate.
- Catch: `SearchPart::Tracks` replaces the rows shown, so each part sends the cumulative list.
- Open: whether resolving an outside result to playable audio belongs in the Musicat backend.
  That is a product, terms and cost question for ADR 0005.

**B. Fan out across accounts in `state`.** Restore every stored account, search them all with
the `gather` pattern, and keep a catalogue per provider (about 150 lines). Then add a provider
to every id and route play, open, library, history, pins and lyrics by it, adding a third playback
engine. The search half is small. The routing half touches `library.rs`, `playback.rs`,
`pins.rs`, `history.rs` and `lyrics.rs`, and it risks the side effects of restoring accounts
(Spotify's dealer and Soloist workers) and drift from upstream.

## The session in flight

Another session's unpushed `musicat-search` branch (`5f4b3045`) shows outside sources in
sections of their own. That matches the original Desktop behaviour, but not the owner's later
rule of one ranked list ([ADR 0005](../../decisions/0005-unified-search-across-providers.md)).
How it makes outside hits playable was not reviewed here.
