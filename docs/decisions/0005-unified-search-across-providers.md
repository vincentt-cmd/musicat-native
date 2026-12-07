# 0005. One progressive search across Musicat and external providers

Status: Proposed. The product rules are the owner's; the mechanism is not designed yet.
Recorded December 7, 2026.

## Update, December 7, 2026: sections replace the single list

The owner's Step 3 instruction of December 7 replaces the "one ranked list" rule below:

- Musicat library results show first, as soon as they are ready.
- Each enabled external source loads on its own, in its own labelled section. A slow or failed
  source leaves the Musicat results usable. Results from a superseded query are discarded.
- Album, live, session, clean and alternate edits are told apart from metadata. Distinct
  recordings stay separate even when their titles match.
- A Musicat pick plays the exact upload id. External results keep their own source ids. A
  substitute recording is only ever the listener's explicit choice.
- In this step, picking an external result opens it on the service's site. In-app external
  playback is a later change.

The rest of the December 6 rules stand where they do not conflict, including preferring
Musicat's lossless copy of the same recording. The mechanism will be measured by the
[federated search benchmark](../research/search/federated-search-benchmark.md), which is
separate from the library-search benchmark (ADR 0004).

## Product rules already given (December 6, 2026)

- Musicat, YouTube Music and SoundCloud results appear in one ranked list, labelled by source.
- Relevance first. A result the listener recently picked that still matches surfaces again.
  Popularity breaks ties among similarly relevant results.
- Musicat is preferred when it holds the same recording in lossless. A popular original may
  outrank a Musicat cover.
- Musicat results show as soon as they are ready. A provider that fails or is slow does not
  remove what others returned.
- A picked upload plays that exact recording. Recordings keep their own lyrics, likes and
  playlist entries.

## What exists (read from code)

- A provider registry: `music::MusicProvider` and `music::MusicApi`, with each provider in its
  own crate and registered in `crates/sonora/src/main.rs`.
- `state::Search` asks **one** provider, the one being browsed. It debounces for 250 ms, aborts
  the request when the query changes, shows partial answers through `search_with_preview`, keeps
  what a failed part showed before, and ranks hits per term across title, artist and album.
- A YouTube provider. There is no SoundCloud provider in this repository. Upstream has an
  unmerged `feat/soundcloud` branch.

## What the proposal adds

Asking several providers at once for one query, each with its own deadline and typed outcome
(results, empty, timeout, offline, refused, rate limited), merged into one list without waiting
for all of them.

## Open questions

- Where the fan-out lives: a new entity in `state`, or a composite `MusicApi`. The first keeps
  per-provider outcomes visible to the view.
- How relevance is compared across providers that each rank their own way and return no scores.
  Re-ranking in the client with one scorer, as `state::Search` already does, is the candidate.
- How "the same recording" is established between a Musicat upload and an external result
  without ISRCs, which no upload has today.
- Whether SoundCloud waits for upstream's branch or is left out of the first version.
- How much reordering is acceptable as late results arrive.

## Relation to other records

Independent of [0004](0004-library-search-engine.md): whichever engine answers for the Musicat
library, it is one provider among several here.
