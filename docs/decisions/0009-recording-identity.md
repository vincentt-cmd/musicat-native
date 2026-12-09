# 0009. What makes two rows the same recording

Status: Proposed. Gate C of the [decision gates](../research/architecture-review-roadmap.md#decision-gates). Recorded
December 7, 2026.

## Context

Exact-recording playback is a product invariant ([0002](0002-r2-media-and-exact-recording-playback.md)):
a pick plays that exact upload, and a substitute is only ever the listener's explicit choice.
Three places need a definition of "same recording":

- grouping duplicates in Musicat's own library;
- telling cuts apart in search (studio, live, acoustic, remaster, clean, explicit, edit);
- deduplicating results across providers in federated search ([0005](0005-unified-search-across-providers.md)).

Measured December 7, 2026: the library's tracks carry title, artist, album, duration, year,
explicit and format, and no ISRC. Read from code: today's version detection, in the benchmark
and in the clients, is a word list over titles.

## Vocabulary (from the December 7 research; terms adopted for discussion, model not approved)

The [recording-identity research](../research/recording-identity.md) separates five things
this record previously called "recording":

| Term | Meaning | Example |
|---|---|---|
| Recording | One performance captured once | The studio take of a song; a live take is a different recording |
| Audio version | One mastering or edit of a recording | The 2011 remaster, the radio edit, the clean edit |
| Provider listing | One item in one source's catalogue, with that source's id | A YouTube video, a SoundCloud track, a Musicat upload's listing |
| Playable asset | The bytes a client actually plays, with a stable id | A Musicat upload in R2, addressed by its upload id |
| Timeline compatibility | A verified relation saying positions in one asset map to another | Lets lyrics timing or a Listen Together position move between two assets |

"Exact-recording playback" in [0002](0002-r2-media-and-exact-recording-playback.md) is, in
these terms, exact *playable asset* playback: a pick plays that upload id.

## Read from code, December 7, 2026

- **A fingerprint already exists.** The legacy music-app has a `track_fingerprints` table
  (`supabase/schema.sql:683`). It holds a fingerprint of the first 40 seconds, computed in
  `src-tauri/src/fingerprint.rs`.
- **The duplicate finder merges destructively.** `sameRecording` and a union-find
  `findDuplicates` live in `src/lib/duplicates.ts` (lines 54 and 97). `keepOnly` (line 129)
  calls `merge_track_history` (`schema.sql:694`) and then deletes the other copies. It is
  owner-run, but it rewrites history onto one upload id and removes the others.
- `tracks.isrc` exists (`schema.sql:980`) but no row has a value.
- `external_tracks` is keyed `(provider, provider_id)` and marked "NOT APPLIED" in the schema.
- `content_sha256` has a global unique index, so byte-identical uploads cannot coexist.
- Playlist primary keys do not allow the same track twice.
- Desktop drops a SoundCloud result when a YouTube result matches within 10 s of duration, so
  distinct versions can be hidden from search.

## Options

Each option is a rule for linking *provider listings and playable assets* to *recordings*
and *audio versions*. None of them links timeline compatibility; that needs audio alignment.

| Option | For | Against |
|---|---|---|
| A. Title and artist, plus version words | Works on any metadata | Links different recordings whose titles match; misses unlabelled live takes and audio versions |
| B. A plus duration tolerance | Separates most live takes and edits cheaply | Two audio versions of one recording (remasters) often have the same duration |
| C. ISRC first, then B | An ISRC names a recording, when present and correct | No upload has one today; audio versions sometimes share or swap ISRCs, so it cannot tell them apart |
| D. C plus release and track position | Strongest without audio | Needs release data that uploads often lack |
| E. Audio fingerprint | Evidence of the same audio version | A first-40-seconds fingerprint already exists in the legacy app (above), but its accuracy, coverage and licensing for Musicat are unmeasured. Not evaluated in this gate |

## How it will be decided

By the [recording-identity evaluation](../research/search/validation-plan.md) (section 3),
must-have items only:

- options A–D on about 500 MusicBrainz work groups plus the T0 library;
- labels at two levels, *same recording* and *same audio version*;
- precision and recall at each level, with the wrong-recording merge rate (target 0) and the
  wrong-version merge rate reported separately;
- an "ISRC only" matcher as a negative control;
- not yet reconciled: the plan's matchers add the version-word rule last, after release and
  track position, while options A–D above include it from A. Before the evaluation runs, either
  the plan also runs A–D with the rule or these options are restated; which is not decided;
- a person checks a sample of 100 group members first.

Timeline compatibility is out of scope for this gate (see the
[validation plan, section 3.4](../research/search/validation-plan.md)).

This gate does not wait for gates A, B or D. Its rules feed gate D's dedupe and gate A's version
handling.

## Constraints on any outcome

- Never merge two different recordings automatically. When unsure, keep them apart.
- Stable upload ids are never rewritten by an identity rule. Grouping is a view, not a merge of
  rows.

## Research direction (proposal, not approved)

The research proposes an additive, reversible identity layer: new tables that link existing
upload ids and provider listings to recordings and audio versions, with the evidence for each
link and the matcher version that made it. Nothing existing is rewritten; links can be removed.
It explicitly advises against migrations, automatic merges and bulk fingerprint jobs on the
strength of the report alone (section 11.2). Its owner questions (section 11.1) include whether
remasters are separately selectable, what a like attaches to, and whether Listen Together allows
timeline-compatible alternate assets.

## Open conflict needing an owner decision

The legacy duplicate finder's `keepOnly` contradicts the constraint above: it moves history to
one upload and deletes the others. Before any identity work ships, the owner decides whether
that flow is retired, kept as an explicit owner-only cleanup outside the identity layer, or
replaced by a non-destructive "hide duplicates" view. This record does not change it.
