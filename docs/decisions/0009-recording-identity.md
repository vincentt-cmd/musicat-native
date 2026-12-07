# 0009. What makes two rows the same recording

Status: Proposed. Gate C of the [decision gates](../ROADMAP.md#decision-gates). Recorded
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

## Options

| Option | For | Against |
|---|---|---|
| A. Title and artist, plus version words | Works on any metadata | Merges different cuts whose titles match; misses unlabelled live or remastered cuts |
| B. A plus duration tolerance | Separates most edits and live cuts cheaply | Remasters often keep the duration; tolerance must be tuned |
| C. ISRC first, then B | ISRC identifies a recording exactly, when present and correct | Uploads rarely have ISRCs; remasters sometimes reuse them |
| D. C plus release and track position | Strongest without audio | Needs release data that uploads often lack |
| E. Audio fingerprint | Ground truth for "same audio" | Out of scope now: compute, storage, licensing |

## How it will be decided

By the [recording-identity evaluation](../research/search/validation-plan.md) (section 3),
must-have items only:

- options A–D on about 500 MusicBrainz work groups plus the T0 library;
- the precision and recall of "same recording", and the wrong-recording merge rate (target 0);
- a person checks a sample of 100 group members first.

This gate does not wait for gates A, B or D. Its rules feed gate D's dedupe and gate A's version
handling.

## Constraints on any outcome

- Never merge two different recordings automatically. When unsure, keep them apart.
- Stable upload ids are never rewritten by an identity rule. Grouping is a view, not a merge of
  rows.
