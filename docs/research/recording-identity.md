# Musicat: Recording identity, catalog metadata and cross-provider resolution

**Research and engineering handoff — 2026-12-07**  
**Status:** Proposed architecture; not approved for implementation.  
**Target repository path:** `docs/research/recording-identity.md`

## 1. Executive decision summary

Musicat should own a provider-neutral identity system, informed by MusicBrainz but not dependent on a MusicBrainz ID for every playable item. A single universal `song_id`, ISRC, title hash, provider identifier, or acoustic fingerprint cannot express all of the distinctions that Musicat needs.

The recommended model distinguishes the composition/work, recording, audio version/master, release group, release edition, release track, source listing and playable asset. A separate, explicitly verified timeline-compatibility relation supports synchronized playback and lyrics. These are related concepts, not interchangeable identifiers.

This separates four decisions that other systems frequently conflate:

1. Are these results about the same musical work?
2. Are they the same performed and edited recording?
3. Are they the same particular master/cut and compatible playback timeline?
4. Is this particular user currently authorized and technically able to play the selected source?

Use MusicBrainz core metadata to enrich identities; use Chromaprint and, where permitted, AcoustID to discover candidates from authorized audio; adopt beets-style explainable distance scoring, Music Assistant-style version-aware provider comparison, ListenBrainz-style asynchronous mapping and read projections, and Nuclear-style provider capability boundaries. Do not adopt any project's identity semantics wholesale. Musicat's default should prioritize preventing wrong-recording playback over maximizing the proportion of matches.

**Decision requested:** approve the conceptual boundaries and evaluation phase, not a database migration, service purchase, or code implementation.

## 2. Method and evidence quality

This review uses publicly accessible source files and upstream policy pages, inspected on the date above. Links in the source register identify branch and path, and relevant symbols or line ranges where available. Branches are mutable; this pass did not retrieve immutable commit SHAs for all repositories. Before borrowing code, pin the exact upstream commit, inspect its license and dependencies, and run the relevant tests. No upstream project was executed, no audio was downloaded or fingerprinted, and no precision, latency or throughput results were measured. This is a source-reading study, not an empirical benchmark.

Labels throughout:

- **CODE:** behavior directly observed in implementation excerpts or schemas.
- **DOC:** upstream documentation or policy, not independently demonstrated by execution.
- **INFERENCE:** consequence of the inspected behavior, not a claim about upstream intent.
- **PROPOSAL:** Musicat design recommendation, subject to review and tests.
- **OPEN:** unresolved verification or decision. An unavailable file is not proof a feature does not exist.

The two Musicat project handoffs dated December 6 were also read: `Musicat-Engineering-Notes.md` and `Musicat-Lyrics-Research-and-Handoff.md` (internal project context, not a live repository audit). They report stable upload IDs, selected-upload R2 resolution, Supabase Auth/Postgres, existing private session channels, a durable queue, and a native TTML renderer prototype. A current SoundCloud failure path reportedly searches YouTube for a replacement. The lyrics handoff reports wrong-cut first results on four of eight LiriQo lookups and no listening-based verification in that sample. These are reported project observations, not newly reproduced results. This proposal is intentionally independent of the existing database, language and hosting choices.

## 3. Vocabulary and identity contract

| Entity | Meaning | Example or counterexample |
|---|---|---|
| Work | Composition, not a particular audio performance | A cover may share a work with an original but not its recording. |
| Recording | Performance plus creative mix/edit, before purely technical mastering (Musicat conceptual grouping) | Studio original, live take, remix, clean edit, radio edit: distinct unless evidence proves an exceptional case. |
| Audio version | A specific master, mix representation or delivery cut of a recording, with explicit timeline definition | Original master vs remaster; radio edit normally belongs to a different recording, not merely a different codec. |
| Release group | Abstract album/single grouping | Original album and deluxe reissue may belong to one group. |
| Release | Specific issued edition | Japan CD, digital deluxe, 2017 reissue. |
| Release track | Position/credit/title on a release medium | Disc 2 track 4 can reference a recording also on a compilation. |
| Source listing | Provider-namespaced catalog object and revision | A Spotify, Qobuz or SoundCloud listing. |
| Asset | Immutable audio object or external playback target, with encoding and integrity details where accessible | FLAC original, MP3 transcode, authorized provider playback reference. |
| Timeline compatibility | Evidence of matching musical events along two playback clocks, with a transform and bounded error | Same master with a short encoder offset; not necessarily byte-identical. |

A version is a Musicat abstraction, not a direct MusicBrainz entity. Preserve an edition/master distinction even where MusicBrainz or ISRC assignment policy considers the underlying recording the same. A release track may identify the recording before its specific audio version is known; use an unresolved version rather than inventing one. A recording may have no known work, multiple work relationships (medleys), no MBID, and many versions. A work is not mandatory for ingestion or playback.

**Equality ladder:** byte-identical asset > equal decoded signal under a defined decoding protocol > same verified version > same recording > same work. The ladder is not a set of automatic implication rules: identical bytes can have misleading labels, a shared recording may have incompatible timings, and musical timeline equivalence does not prove master equivalence. Provider IDs identify listings, not universal recordings. Rights/availability are independent at every level.

## 4. Upstream research findings

### 4.1 MusicBrainz: normalized relational catalog and stable IDs

**CODE — [MB1–MB3].** The SQL separates recording rows (internal integer ID and public UUID, title, artist-credit reference and optional length) from release track rows. Tracks carry their own UUID, medium, sequence and recording reference. Artist credits are ordered artist references with credited names and join phrases. ISRC is modeled separately from recording; it is not the recording's primary key. `Recording.pm::_merge_impl` consolidates related metadata, reassigns track references, and preserves access through GID redirects.

**DOC — [MB4].** A recording spans reused audio on multiple releases, including ordinary mastering differences; new mixes and live performances normally have separate recording identities. The recording length is derived from the lower median of available associated track lengths (where appropriate), so it need not equal the duration of an individual file or provider version.

**CODE / DOC distinction:** schema relationships and merge path were inspected. Full editorial rules, all relationship types and every length recalculation trigger were not audited. An external MBID can be wrong, obsolete, a release-track ID mislabeled as a recording ID, or missing entirely. Validate entity type and preserve redirected IDs.

**Musicat implications:** adopt independent IDs and relational modeling; retain MusicBrainz as a namespace of external claims. A canonical display album is a projection, not a replacement for a release-track foreign key. Build an explicit version/master layer because an MB recording ID deliberately does not resolve all master distinctions. Ingest core artist aliases and credit data, not an alias-to-name equality rule: homonyms and unrelated artists with identical names are commonplace. Use typed relationship links and retain editorial provenance.

**Reuse:** use CC0 core catalog data and independently implement the conceptual model. Do not copy GPL server code into a differently licensed application without review. MusicBrainz is not an audio provider.

### 4.2 ISRC: useful external claim, inadequate exact-version key

**DOC — [I1].** The assigning authority expects new materially modified recordings to receive new codes. Ordinary remastering can legitimately retain the old ISRC; edits and material creative changes normally require a new one. A code is intended to identify a recording, not an album edition, encoding or particular physical file. Assignment intent does not ensure actual distributor metadata is correct.

**PROPOSAL:** preserve original and normalized ISRC values; normalize case and permitted separators, validate format (`^[A-Z]{2}[A-Z0-9]{3}[0-9]{7}$` for the structural check used by MB), and distinguish structural validity from authoritative assignment. Never infer recording date from the year digits alone. Do not issue ISRCs for third-party recordings. Treat missing values, placeholders, duplicated codes, conflicts and different ISRCs for apparent equivalent audio as separate cases. Index the code non-uniquely; store claims with issuer/provider and evidence. A UPC/EAN, barcode or catalog number can help identify an edition, never an individual recording.

**Decision:** same ISRC + strong corroboration may justify a recording-level link, not a version merge or a synchronization entitlement. Conflicting high-trust IDs require investigation; a mismatch is not always a definitive negative because sources can be mislabeled. Do not silently take one provider's word over contradictory audio.

### 4.3 Chromaprint: local acoustic evidence

**CODE — [CP1, CP2].** The generator connects FFT, chroma extraction, temporal filtering and normalization; configurations may remove silence. The fingerprint represents a time sequence of compact integers. The matcher constructs candidate alignment offsets using shared hash portions, then compares aligned windows with Hamming distance. It smooths the error curve and uses changes in that curve to identify segments with matching audio. This can find overlap without assuming time zero is identical. The library's stated objective is near-identical audio identification, not broad musical similarity [CP3].

**PROPOSAL:** use upstream `fpcalc` or library bindings on an isolated worker, not a new DSP implementation. Pin the version, algorithm configuration, sample handling, analyzed time range and binary/dependency build. Keep fingerprints and byte hashes separate. For exact comparison, use full coverage or beginning/middle/end windows, not only a shared introduction. For each alignment record overlap on both sides, start and end offsets, distance statistics and unmatched regions. If A and B share 100 seconds out of a 435-second song, report overlap, not identity. Fingerprints of two remasters may match; EQ, dynamics and edits may not be distinguishable at this representation. Pitch/time changes, short files, noisy rips, silence, medleys and highly repetitive tracks need explicit handling. Fingerprint match alone does not guarantee equivalent lyric timing or sound quality.

Potential local evidence types:

| Method | Useful for | Not sufficient for |
|---|---|---|
| SHA-256 of stored bytes | Exact object dedup, corruption checks | Equivalent audio in different containers/tags |
| Exact decoded PCM digest | Same decoded samples under pinned protocol | Lossy transcode or altered mastering |
| Chromaprint | Near-identical audio discovery, candidate verification | Master provenance, rights, absolute timing |
| Fine audio alignment | Timeline compatibility over tested windows | Musical work authorship, exact master without additional evidence |
| Audio embedding | Retrieval of stylistically similar songs | Identity decisions |

For PCM hashing, specify channels and their order, sample rate, sample format, sample count, decoder and gapless trimming rules. Do not normalize loudness or resample for an exact digest; that would change the meaning of equality. An independently defined comparison signal may resample for alignment, but is not an exact master digest.

### 4.4 AcoustID: database and fingerprint retrieval infrastructure

**CODE — [AC1–AC4].** `fingerprint.py::extract_query` takes a bounded set of distinct masked fingerprint words, excluding silence; the inspected defaults use 120 words and a start index of 80, with 28 high bits retained. The same file computes a version-dependent fingerprint UUID, SimHash and compressed representation. These are internal fingerprint artifacts, not recording IDs. `data/fingerprint.py` includes a candidate search with duration bounds and overlapping query words, then a comparison score (`acoustid_compare2`). `fpstore.py::FpstoreClient` also exposes a separate search backend with configurable candidate limit, minimum score and timeout. The README describes the public service implementation as not supported for general self-hosting. The exact production routing between search implementations and the internal fpstore index algorithm were not fully traced.

**DOC — [AC5–AC7].** Public lookup accepts a fingerprint and whole-track duration and may return AcoustID IDs plus associated MusicBrainz information. Crowd-sourced relationships may be wrong or disabled. The service is free only for noncommercial usage, with commercial plans available. As of this review, it documents a change requiring user keys on public lookups starting January 1, 2027. Verify that policy and commercial access before integrating. Database fingerprints/metadata are CC BY-SA 3.0, while the MusicBrainz–AcoustID mapping is CC0.

**PROPOSAL:** optional AcoustID discovery adapter, not a playback dependency. A search response can link several plausible recordings; retain the returned alternatives and evidence, not just the top ID. Do not interpret its score as a calibrated probability of exact version equality. Consider a private fingerprint index for authorized Musicat uploads and audio from providers that explicitly allow this operation. Do not automatically submit user fingerprints or metadata to the public service. Permission gates must cover both external lookups and submissions.

**Scale:** separate query keys from large fingerprint payloads; retrieve candidates from a duration-aware inverted index, then run alignment only on a bounded shortlist. Use a versioned index and background rebuilds. At high scale, license a recognition service or benchmark a dedicated fingerprint-store implementation instead of assuming a fork of the public AcoustID server is a turnkey product.

### 4.5 ListenBrainz: messy observations, canonical projections, enrichment

**CODE — [LB1–LB4].** `canonical_musicbrainz_data.py` builds a search key by combining artist credit and recording name, lowercasing, removing non-word characters and transliterating. It creates canonical-recording mappings for duplicate lookup keys and coordinates swapping rebuilt tables. `canonical_recording_redirect.py` deduplicates mappings per recording MBID. `canonical_recording_release_redirect.py` maps recordings onto a chosen release projection. `mb_metadata_cache.py` collects recording identifiers, ISRC lists, ordered artists, selected release details and URL relations in a cache suitable for application reads; it also includes incremental refresh queries.

**DOC — [LB5–LB6].** ListenBrainz documents fuzzy name retrieval through Typesense, asynchronous mapping of incoming messy metadata, and a distinction between identifiers submitted by clients and server-resolved mapping. Unresolved submissions can remain in the listening system without a mapping.

**INFERENCE:** the combined lookup key is a lossy aggregation key: `AB` + `C` may collide with `A` + `BC`; versions with identical displayed names may also collide. This is acceptable for some listening-statistics projections but cannot prove audio equivalence. Likewise selecting a representative album for display is different from identifying the album the user actually played.

**PROPOSAL:** record immutable playback observations first, map asynchronously, and version analytics projections. Keep original provider ID, actual asset, metadata snapshot and identity-at-listen-time even when canonical mappings change. Allow historical aggregates to be recomputed after corrections while preserving raw observations. Use source-index generations and atomic index switching for zero-downtime rebuilds. Do not copy the concatenated text lookup key or adopt the analytics canonical recording redirect as exact playback identity.

### 4.6 beets: candidate scoring, album assignment and human confirmation

**CODE — [B1–B4].** `autotag/distance.py::track_distance` adds penalties for title, relevant artist credits, duration beyond a grace interval, track/disc positions, recording/release-track IDs and source mismatch. The length penalty is a capped ratio. The inspected config assigns different weights to these fields and sets the duration grace/max to 10/30 seconds. `autotag/match.py` uses a linear assignment library for matching an album's local items to candidate tracks and records unmatched items. Its recommendation procedure considers best distance, separation from runner-up and penalty-based confidence caps. `beetsplug/chroma.py` contributes candidates and ID penalties from AcoustID-derived recording matches via the MusicBrainz plugin.

**INFERENCE:** beets solves metadata tagging, where approximate release choices may be accepted by an operator. The defaults are much too forgiving to guarantee exact cuts. For example, a 9-second difference can carry no length penalty. A strong recommendation threshold does not by itself mean a probability of correctness.

**PROPOSAL:** reuse permissively licensed implementation ideas or independently implement a small deterministic scoring framework with per-feature explanations, candidate margins and hard disqualifiers. For album imports, use minimum-cost bipartite matching with missing-track dummy nodes and disc/position penalties rather than greedy per-track selection. Keep release identification and recording identification distinct. Use batch evidence for better candidates without letting a wrong album selection override strong recording conflicts. Album layouts with bonus tracks, missing discs, duplicate recordings and compilations require explicit negative fixtures. Do not copy the default weights or thresholds as Musicat's production settings.

### 4.7 Navidrome: source-facing reference vs local media file

**CODE — [N1–N3].** `model/mediafile.go` includes a local media-file identity and distinct MusicBrainz recording, release-track and album fields. The plugin metadata interface distinguishes abstract `SongRef` matching information from a playable local track and includes IDs, artist details, ISRC and duration. The inspected `core/matcher/matcher.go` applies ID, MBID, ISRC, then text strategies, skipping already matched inputs. It filters out missing media, batches artist resolution, uses Jaro–Winkler for string comparison and has result deduplication that preserves repeated identical inputs. The ISRC path chooses a preferred local item using rating/star and release-related ordering, rather than establishing master equivalence.

**PROPOSAL:** adopt the distinction between a provider/agent reference and a playable asset, batched resolution and separate artist-role matching. Keep input playlist positions even when results repeat. Do not reuse early success by MBID or ISRC for strict playback, or treat favorite/rating sorting as evidence. A private library can pick the listener's favorite file; a global platform must preserve alternatives, uncertainty and rights. Navidrome is GPL-3.0; use architectural patterns unless compatible code use is approved.

### 4.8 Polaris: file identity, index construction and library views

**CODE — [P1–P2].** `src/app/index/collection.rs` defines songs with physical and virtual paths and descriptive metadata; its collection keys songs by virtual path. Album membership is separate, and album retrieval sorts by disc and track number. The observed album key examples use artist references and album name. `src/app/index.rs` constructs dictionary, collection, browsing and search views from scanned song data and resolves songs by virtual paths. The scanner and search implementation files could not be fetched in this session; conclusions are limited to collection and index code.

**INFERENCE:** path keys are appropriate for selecting an existing file, but do not prove equivalence across paths or providers. Album title plus artist is not a sufficient release edition key. Library-view rebuilding is reusable as a read-model pattern, not a global identity scheme.

**PROPOSAL:** keep stable asset IDs rather than paths in user references, and derive denormalized browse/search representations from the catalog. Preserve exact file lookup for uploads. MIT licensing makes targeted reuse possible, but the Rust in-memory index is not the recommended authoritative global catalog.

### 4.9 Nuclear: independent provider capabilities

**CODE — [NU1].** `packages/player/src/services/providersHost.ts` registers providers by kind and ID, tracks active selections per kind and chooses fallback providers when a registered provider is removed. Capability categories include metadata, streaming, discovery, lyrics and playlists. This file establishes provider selection, not recording equivalence. The stream-verification and end-to-end cross-provider playback algorithms were not fully traced here; no claim is made about their correctness or absence.

**PROPOSAL:** separate search, catalog lookup, authorized playback, lyrics and recommendations interfaces. Returning a stream from a different provider must pass Musicat's identity and entitlement policy before playback. A provider registry can make selection composable; it cannot itself authorize substitution. Retain all provider-native identifiers and an explicit source selection. Nuclear's AGPL-3.0 is a significant license consideration; design independently rather than copy the registry.

### 4.10 Additional project: Music Assistant (strong cross-provider reference)

**CODE — [MA1].** `music_assistant/helpers/compare.py` contains both track comparison and album-tracklist comparison. Its strict path can preserve remasters before evaluating shared external IDs, then checks title, credited artists, version and explicitness; shared secondary identifiers are corroborated with duration. The code defines several duration tolerances, including 8 seconds for ISRC-assisted matching and 2 seconds for some metadata-only album-position checks. Its ranked confidence path distinguishes more authoritative release evidence from likely recording matches. Album tracklist evidence depends on valid disc/track positions and can report insufficient evidence rather than forcing a match.

**INFERENCE:** this is a closer reference for Musicat than personal-library taggers because it explicitly handles cross-service matching and version ambiguity. Still, its Boolean convenience comparator can short-circuit on IDs before checking every version signal; its policies are not automatically appropriate for a lossless, exact-playback product. Read the confidence classifier and tests at a pinned commit before adapting any rule. Do not call a metadata-derived `EXACT` result byte- or timeline-exact in Musicat.

**PROPOSAL:** prioritize Music Assistant for the next implementation-oriented review, especially album editions, credit grouping, remaster handling, confidence levels and provider-mapping lifecycle. Use own typed relation decisions and thresholds; verify the upstream repository/file license before copying.

### 4.11 Additional references: Picard and audfprint

**DOC — [X1].** Picard provides a user-driven workflow for fingerprint scans and explicit association with release metadata. The direct `picard/acoustid.py` path did not resolve; a complete Picard source audit remains open. Do not describe its internal scoring as verified.

**CODE — [X2].** audfprint's matcher exposes candidate track IDs, matching hash counts, timing skew and optional time-range information. Its offset-consistency approach is useful for fragment recognition. **PROPOSAL:** compare a landmark fingerprinting tool against Chromaprint for edits, partial clips and offset discovery if the benchmark demonstrates a need. It requires an indexed reference collection; it does not supply a global identity catalog. Audit code license and runtime dependencies at the selected revision before use.

### 4.12 Relative usefulness for Musicat

| Reference | Strongest contribution | Limitation / recommended posture |
|---|---|---|
| MusicBrainz | Catalog schema, credits, relations, redirects | Adopt concepts and licensed metadata; not an exact-master authority |
| AcoustID | Large-scale fingerprint retrieval pattern | Optional licensed lookup; self-hosting not turnkey |
| Chromaprint | Reusable audio fingerprint generator | Adopt as local evidence, not definitive identity |
| ListenBrainz | Event mapping and asynchronous read projections | Analytics canonicalization must not control playback |
| beets | Weighted scoring, assignment, abstention | Adapt algorithms; thresholds too broad for strict use |
| Navidrome | Abstract song reference to playable file | Resolution goals favor convenience |
| Polaris | Indexed browse/search views and file selection | Not a global recording identity engine |
| Nuclear | Provider capability architecture | Provider selection does not prove identity |
| Music Assistant | Version-aware cross-provider comparison | Closest comparator; refine for evidence and exactness |
| Picard | Human review and tag workflow | Further source inspection required |
| audfprint | Fragment/time-offset matching | Optional specialized benchmark |

## 5. Proposed target architecture (not an implementation decision)

### 5.1 Identity graph and ownership boundaries

Use internally minted, opaque stable IDs. External IDs are evidence and navigation keys, never the primary identity of a Musicat recording. Store both relationships and the observations that justified them. A relational catalog with typed edges is sufficient; a graph database is not required to represent this graph.

```mermaid
flowchart TD
  W[Work] -->|performed as| R[Recording]
  R -->|rendered as| V[Audio version]
  G[Release group] --> E[Release edition]
  E --> T[Release track occurrence]
  T --> R
  T -. verified version .-> V
  P[Provider item] -. asserted mapping .-> T
  P -. asserted mapping .-> V
  V --> A[Audio asset]
  U[Library item / upload] --> A
  L[Timed lyric revision] --> V
  S[Playback event] --> U
  S --> P
```

Arrows represent conceptual associations, not mandatory cardinality. An upload can exist before any global mapping; a provider item can be known to represent a recording without a verified version; a medley can relate to several works; an event need not reference both an upload and a provider item. Never fabricate a version link to satisfy a non-null constraint. Keep release context separate from audio identity even when a provider only supplies one flattened track object.

| Entity | Essential fields / invariants |
|---|---|
| `artist` | internal ID, display name, disambiguation, status |
| `artist_alias` | artist ID, spelling, locale/script, alias type, source, confidence; aliases are not globally unique |
| `artist_credit` / `credit_part` | ordered artist links, credited display spelling, join phrase, roles; preserve provider presentation |
| `work` | optional composition ID, title, writer relationships, external claims; never a playback key |
| `recording` | title, credit ID, performance/mix classification, optional representative duration, status |
| `audio_version` | recording ID, version kind, edition/master notes, measured duration/sample count when known, timeline status; unknown is explicit |
| `release_group` | logical album/single family, primary and secondary type |
| `release_edition` | group ID, title, barcode claims, date with precision, country, label, catalog number, edition qualifiers |
| `release_track` | edition ID, medium/disc, position, printed number, credited title/artist, recording ID nullable, version ID nullable |
| `provider_item` | provider namespace, object type, opaque native ID, optional market/catalog scope, current snapshot pointer, availability status |
| `provider_snapshot` | source metadata, observed timestamp, expiry, normalization version, source revision; raw payload only if permitted |
| `external_identifier_claim` | subject type/ID, namespace, normalized value, original value, observation ID, status, confidence, dates; nonunique for ISRC/fingerprint and disputed MBIDs |
| `mapping_assertion` | typed endpoints, relation, decision, evidence set, matcher version, actor, revision, superseded/revoked timestamps |
| `fingerprint_observation` | asset reference, algorithm/version/config, analyzed duration, coverage, data reference, optional external ID; privacy scope |
| `audio_asset` | storage or authorized stream locator, byte digest if accessible, decoded digest if computed, codec/sample format/duration, version link if accepted |
| `library_item` | existing stable upload/library ID, owner/scope, asset ID, user edits, availability; no forced global canonicalization |
| `identity_redirect` | entity type, old ID, survivor ID, merge transaction, active interval; prevent cycles |
| `lyric_revision` | audio version or verified timeline, language, kind, native format, source attribution, rights/expiry, timing validation state |
| `listen_event` | immutable event ID, actor, time, actual played reference, recording/version resolution as known, duration/progress, context, dedupe key |

A provider item's natural key is `(namespace, object_type, native_id, catalog_scope)`; avoid unnecessarily splitting globally stable IDs by country, but attach availability by market/account as separate observations. A provider can reissue or repoint an ID; history must retain the old snapshot and mapping. Never expose credentials or private paths in provider metadata.

**Relationship taxonomy.** Distinguish `same_recording`, `same_audio_version`, `timeline_compatible`, `same_decoded_audio`, `same_bytes`, `release_occurrence_of`, `alternate_master_of`, `edit_of`, `live_version_of_work`, `cover_of_work`, `possible_match`, `not_same_recording`, and `not_same_version`. Same bytes imply same decoded content under the same decoding semantics; neither a work link nor a recording link implies timeline compatibility. Alternate master is a separate Musicat version, not necessarily a separate MusicBrainz recording. A version relation is stronger than recording equivalence; exact-byte and decoded-audio claims carry their own digest definitions. Do not infer `same_audio_version` through chains of weak pairwise matches. Record symmetric relations canonically and maintain explicit direction for derivation relations.

### 5.2 Evidence model

Keep source claims distinct from accepted identity. Each evidence item records source, source object ID, observed value, extraction method, observed time, relevant rights policy, input snapshot digest, confidence class, and independence group. Candidate decisions reference immutable evidence IDs and policy version. Example: Spotify and a downstream aggregator repeating its ISRC count as one metadata lineage; two identical lyric timing arrays from affiliated providers count as one timing lineage. A tag copied from MusicBrainz is not an independent corroboration of a MusicBrainz lookup.

Conflicts should be first-class, not last-write-wins. A manual accepted or rejected mapping takes precedence over automated proposals until explicitly reviewed; retain the conflicting new evidence for investigation. Versioned canonical display preferences are separate from the facts used for matching. Users can change their own display labels without changing global recording identity.

## 6. Proposed matching pipeline

### 6.1 Normalize without destroying distinctions

Store original values and derive versioned lookup keys. Use Unicode NFC for display-preserving storage and a separate NFKC/case-folded search key; normalize whitespace, punctuation variants and typographic quotes. Use diacritic-insensitive and transliterated keys for recall, not identity. Avoid ASCII-only canonicalization; scripts can collapse into identical transliterations. Use locale-specific aliases only when supported by provenance. Do not blindly split artist names on ampersands or commas (Earth, Wind & Fire is one artist). Prefer structured artist IDs and ordered credits; parse feature/with tokens conservatively when only text is available.

Maintain a title base, complete title, structured version facets, raw suffixes, and unknown/unparsed qualifiers. Parse bracketed and trailing qualifiers (live venue/date, acoustic, demo, remix/remixer, edit/radio edit, extended, instrumental, karaoke, mono/stereo, clean/explicit, remaster year, sped-up/slowed, language and session markers). Preserve unknown parenthetical material; a parenthesis can be part of the real title. Distinguish album edition modifiers from track-level qualifiers. Never remove the qualifiers from final comparison. Explicitness is tri-state; missing is not clean. A deluxe release does not imply different audio. A remastered album name is evidence, not proof that every included track was remastered.

Normalize ISRC by removing permitted separators and uppercasing; validate the twelve-character pattern and retain original value. Do not infer recording release year from the year component. An invalid value stays a rejected claim rather than a lookup key. Normalize UPC/EAN with check digit and preserve leading zeros; use at release level only. Handle track/disc positions as structured integers plus original text; duration in integer milliseconds, with source precision and measurement method.

### 6.2 Candidate generation: high recall, bounded work

1. Exact provider object key: refresh known mapping, revalidate when its material metadata changes.
2. Valid external identifiers: look up all matching MBIDs (including redirects), ISRCs and other supported crosswalks. Do not select the first match.
3. Exact digest for authorized local media; decoded digest if available. Fingerprint retrieval locally or via permitted AcoustID lookup, with duration/coverage gates.
4. Metadata blocking: normalized title plus resolved main artist, aliases, alternate scripts, duration windows; use trigram or full-text candidate retrieval, not global pairwise fuzzy comparison.
5. Release context: UPC/catalog number, release group, edition qualifiers, medium/disc/position, tracklist neighborhood; use constrained assignment for whole-album imports.
6. Broader fuzzy fallback with capped candidates and explicit truncation/ambiguity reporting. Missing artists or durations lower confidence; they do not make all catalog rows candidates.

Candidate generation can run in parallel with per-source budgets and cached results. Union by internal candidate ID, retain all evidence; avoid treating discovery rank as probability. Private uploads are never sent to external services or compared across users without an explicit policy and consent.

### 6.3 Hard gates and negative evidence

Apply relation-specific conflict checks before ranking. A known different performance, live venue/date, mix, edit, clean/explicit cut or instrumental/vocal mismatch blocks exact-version matching. A credible same-recording identifier with such a conflict becomes a review case rather than an override. Different masterings can be accepted at the recording level when justified, not the version level. Contradictory durations beyond the calibrated tolerance block automatic version acceptance unless a verified alignment explains silence/padding. Different artists with no documented alias/credit relationship are negative evidence. Different ISRCs alone are not a hard negative; the same ISRC alone is not a positive sufficient for exactness.

Use explicit unknown states rather than interpreting absent tags as matching. Exact byte identity can settle the asset-level question despite wrong text tags, but the correct catalog association still requires review if claims contradict. Never silently rewrite a user's chosen version or source.

### 6.4 Ranking and decision policy

**Illustrative proposal only; no thresholds have been validated.** Start with interpretable weighted features and separate relation scores, not a universal similarity percentage. A metadata ranking baseline could use normalized title 25%, resolved credits 25%, duration 15%, version facets 15%, release context 10%, and identifier evidence 10%. Missing features should reduce coverage and confidence rather than be renormalized into a perfect score. Exact IDs and fingerprints also drive independent decision rules; do not bury hard evidence inside a weighted average. Log both raw feature values and negative gates.

Duration features can start with bands: within 1 second, 1–3 seconds, 3–8 seconds, and beyond 8 seconds; store absolute and relative deltas, source rounding, measured duration, and alignment residual. Short clips require tighter relative checks; long classical movements or live recordings require separate evaluation. A duration match is never proof. For fingerprint comparisons track aligned overlap, coverage of both files, Hamming error distribution, offset and drift, algorithm version. Do not assume API score is a calibrated probability. A 120-second fingerprint cannot prove the ending of a six-minute track. Test beginning/middle/end and full coverage where authorized audio is available.

| Decision | Proposed minimum evidence / action |
|---|---|
| `identical_asset` | matching cryptographic digest under identical digest semantics; authorize independently |
| `verified_version` | trustworthy shared master identifier or sufficiently discriminative full-audio comparison plus corroboration and no conflicts; manual approval possible with documented evidence |
| `timeline_compatible` | measured alignment and bounded drift/offset over relevant timeline, including ending; may hold for different masters |
| `same_recording` | authoritative consistent recording link or independent corroborated identifiers/metadata/audio evidence; no known performance conflict |
| `probable_recording` | strong metadata ranking but insufficient identity evidence; group visually only if labeled and reversible |
| `ambiguous` | competing candidates, disagreement, weak evidence, or incomplete data; abstain and retain choices |
| `different` | explicit credible negative evidence for the specified relation; never infer every weaker relation is false |

For offline experiments, try metadata scores ≥0.95 and top-two margin ≥0.10 as **review routing** baselines, not production auto-merge permission. Calibrate separately per provider pair, recording class and evidence type. Prefer precision/abstention to aggressive recall. Any automatic acceptance rule must pass a labeled holdout and contradiction suite. Never report a score of 0.99 as 99% probability until independently calibrated. Explicitly allow users to select a candidate without promoting it to a global equivalence assertion.

### 6.5 Albums and graph consistency

For album batches, construct an item-to-candidate cost matrix with unmatched dummy nodes. Use Hungarian/minimum-cost assignment (beets reference) within each candidate edition. Score tracklist coverage, disc positions, ordering, credit/title/version evidence and duration distribution. Penalize missing tracks and conflicts without assuming track count equals identity; bonus tracks, hidden tracks and multi-disc rearrangements are common. A release match can provide evidence for its tracks but never force every track to the same version. Cache release-level results and record algorithm revision.

Do not use unconstrained union-find over all fuzzy edges. A≈B and B≈C do not prove A≈C. Before joining accepted equivalence clusters, check all material negative assertions, anchors, mutually exclusive version facets and scope boundaries; route suspicious bridges to review. At scale maintain cluster summaries and inspect the conflict neighborhood rather than recomputing all pairs. Use explicit cluster membership revisions; weak and directional edges remain outside equivalence closure.

### 6.6 Merges, splits and reprocessing

A merge must be transactional, audited, idempotent and reversible. Lock both canonical IDs in a deterministic order; check revision and constraints; choose a stable survivor; append a merge event and redirects; update materialized membership and enqueue projections through an outbox. Keep original provider snapshots, user library IDs, playlist entry IDs and listen-event source references. Never physically delete audio because catalog nodes merged. For a split, revoke mistaken assertions, allocate/recover separate entity IDs, reassign only evidence-supported mappings, rebuild projections, surface unresolved user references; do not rewrite historical facts. Redirects must be cycle-free and type-safe. Use optimistic revision checks for concurrent reviews and replayable decision histories.

## 7. Feature contracts

| Feature | Correct identity scope | Expected behavior |
|---|---|---|
| Unified search | Recording family + visible variants/occurrences | Local results first; external results independently; collapse verified duplicates without hiding editions; label unknown links; preserve source actions |
| Exact playback | Chosen asset or provider item + verified version | Resolve selected source only; no silent YouTube substitution; signed URLs are temporary locators, not IDs |
| Lyrics | Version or validated timeline, language and revision | No timing reuse across edits solely because of MBID/ISRC; preserve TTML spans and explicit ends, provenance and rights |
| Playlists | Stable entry ID, selected source/asset, optional recording/version | Repeated song entries are intentional; merges update display projections, not silently replace selections |
| Likes | User-selected semantic scope | Define whether a like applies to recording, edition or saved item; do not erase historical preferences |
| Listening statistics | Immutable actual playback event with version and recording projection | Aggregate by recording/work/artist as requested; retain exact played source and original metadata; reproject after corrections |
| Recommendations | Recording-level taste, with optional version preference | Avoid redundant versions in ranked results without losing live/remix preferences; filter by availability and rights after ranking |
| Listen Together | Host's selected version/asset and compatible per-member timeline | Require same authorized asset or verified compatible version; explicit mismatch/unavailable status; never substitute silently |
| Requests | Requested recording/edition intent + independent fulfillment asset | Show match evidence and allow requester/owner to approve a different cut; preserve original request UUID |

### 7.1 Search and selection

Separate search ranking from identity confidence. The text index can return candidate groups with recording ID, available variants, edition context, source badges, match state and user-visible reasons. During fan-out, emit stable result keys and update groups as identity evidence arrives; do not reorder a selected item out from under the user. Unverified results can appear adjacent but remain independently selectable. Search projections must be authorization-filtered before ranking and counting; never leak a private upload through an alias, count, or deduplication badge.

### 7.2 Exact playback and Listen Together

A playback selection should contain a stable selection ID, native provider reference or library asset ID, expected version if known, edition context, and fallback policy. Resolve authorization on every new playback ticket and signed-URL renewal. An expired URL should renew the same asset, not re-search by title. A failed source can offer explicit alternate versions with their differences. Even identical bytes do not transfer ownership or subscription rights between users.

For synchronized sessions, distribute the chosen identity and media timeline definition, session clock/epoch, target position, state sequence and server timestamp. Each member resolves an authorized asset. If compatible timelines differ only by an offset, use a measured mapping and reject drift/nonlinear edits unless the protocol explicitly supports them. Identity agreement is necessary but not sufficient: transport latency, decoder delay, clock skew, crossfade and seeking need their own tests. Suggested initial sync target is under 100 ms steady-state skew on controlled clients; this is a proposed product target, not a measured result. If no compatible source is available, surface unavailable rather than quietly play the wrong cut. Keep private channel membership enforcement independent of matching.

### 7.3 Lyrics and statistics

Store original timed payload and canonical timing representation where licensing allows. Match on recording/version, measured duration, structural markers, first/middle/last vocal alignment, language and timing provenance. Plain lyrics can sometimes be shared across versions where text and rights permit, but synchronized words/syllables need timeline verification. Preserve user corrections separately from automated refresh; use cache keys including version, language, format and revision. Negative cache distinguishes true miss, ambiguity, access denied and provider failure.

Listen events retain what actually played, even if identity mapping improves later. Use a unique client event ID and idempotent ingest; store start/completion/progress separately from identity resolution. Distinguish playback session from countable listen using an explicit product rule; avoid double counting retries, multiple progress reports or reconnects. Recompute recording/artist aggregates with versioned mapping snapshots. Recommendations can group recordings without forcing playlist/playback identity; evaluate artist alias corrections and collaborative-credit attribution explicitly.

## 8. Architecture alternatives and scale

The recommendation is independent of Musicat's current framework. Compare based on integrity, read and write volume, operational complexity, reversibility and external licensing rather than language preferences.

| Option | Strength | Weakness | Decision |
|---|---|---|---|
| Provider ID as universal key | Minimal initial complexity | Vendor lock-in, no robust cross-provider identity | Reject |
| MusicBrainz MBID as universal key | Open interoperable catalog | Coverage gaps, merges, mastering granularity | Use as external anchor only |
| Fingerprint ID as universal key | Audio-derived lookup | Collisions/ambiguity, access, duration and coverage limits | Evidence only |
| Relational catalog + typed assertions + projections | Transactional integrity, constraints, audit, flexible querying | Requires careful indexing and asynchronous projection design | Preferred authoritative model |
| Graph database as primary store | Flexible relationship traversal | Additional operations, consistency complexity, not needed for core access patterns | Reconsider if measured multi-hop graph queries justify it |
| Search engine as primary identity store | Fast retrieval | Weak authoritative merge/audit semantics | Read projection only |
| Separate service for every identity capability | Independent scaling | Distributed transactions and operational burden | Start with bounded modules, extract hot paths based on metrics |

### 8.1 Logical components

- Catalog service: authoritative IDs, claims, relations, merges, rights and review transactions. SQL relational database (Postgres is a strong candidate; equivalent mature transactional systems are viable). Keep authoritative data behind a versioned API.
- Provider adapters: separate metadata/search/playback capabilities, capability-specific quotas, market context and licensing policy; request coalescing, retries, circuit breakers and bounded fan-out.
- Ingestion/enrichment workers: normalize snapshots, fingerprint authorized audio, fetch permitted metadata, generate candidates, evaluate decisions, enqueue review. Native Chromaprint/FFmpeg sidecar or worker isolated from interactive API. No need to force CPU-heavy processing into the desktop language or API process.
- Fingerprint retrieval: initially benchmark AcoustID permitted lookup and a local reference index; at scale use inverted fingerprint-token postings with duration filtering, rare-token weighting, candidate caps and alignment reranking. Separate fingerprint service/index only if workload requires it. Do not assume a vector embedding or generic ANN index is a substitute for time-aligned subfingerprints.
- Search projection: start with SQL full text/trigram plus structured identifiers; move to OpenSearch/Elasticsearch or equivalent if multilingual relevance, ranking, high fan-out or latency measurements justify it. Build from replayable catalog changes, not a second source of truth.
- Playback authorization service and object storage/CDN: stream directly from authorized locators; catalog matching must not be on the steady-state audio hot path.
- Event ingestion and analytics: append events, partition by time, asynchronous aggregation; consider columnar warehouse (ClickHouse or equivalent) when actual event volume and analytical queries exceed relational capacity. User privacy/deletion must propagate to all projections.

Existing Postgres/Auth, R2 and durable jobs are compatible with this design, but are not prerequisites. A Python/Rust/Go/native fingerprint worker and TypeScript API can coexist; choose by profiling and team maintenance. Do not migrate to a new database or microservice architecture merely for architectural symmetry.

### 8.2 Indexes and concurrency

Use unique provider-object natural keys, nonunique `(namespace, normalized_identifier)` claim index, `(recording_id, version_kind)` versions, `(edition_id, medium, position)` occurrences with exceptions for malformed source data, indexed alias lookup, normalized title/artist trigram and duration blocking, accepted mapping endpoint indexes, queue `(state, available_at, priority)` and outbox sequence. Store large binary fingerprint arrays separately where appropriate. Partition high-volume observations/events when operationally beneficial; avoid premature catalog sharding because global identity merges cross shard boundaries. Shard read projections or fingerprint postings when measured.

Durable enrichment jobs use an idempotency key based on source item, material snapshot revision, algorithm/policy version and job kind; transactional lease/heartbeat, bounded retries with jitter, dead-letter review, source-specific rate limits and priority for interactive requests. A stale worker cannot overwrite newer or manually locked decisions. Use outbox consumers with at-least-once delivery and idempotent projection updates; no claim of exactly-once messaging. Track cache age, enrichment lag, index lag, provider failures, candidate truncation, merge conflict rate and manual queue size.

Illustrative capacity planning (not current Musicat metrics): 10 million provider items × 3 KB normalized snapshots ≈ 30 GB before indexes, history, backups and raw payloads. 100 million events × 300 bytes ≈ 30 GB before overhead. Actual sizes may be several times larger. Avoid all-pairs matching (10 million items implies roughly 50 trillion unordered pairs); block to bounded candidate sets, e.g. 100 per changed item as an experimental cap. Measure skew from popular names and compilation albums. Full audio processing costs depend on runtime and legal access; benchmark seconds of CPU per audio minute, peak memory, and cost per successful mapping before bulk jobs.

### 8.3 Security, privacy and data lifecycle

Apply authorization before reads and streaming, never after deduplicating global/private items. Use scoped identities or opaque private asset references; a global digest lookup can become a membership oracle. No cross-tenant disclosure of matches, fingerprints or filenames. Obtain explicit opt-in before sending private track metadata/fingerprints to external lookup providers. Keep provider credentials server-side and redact source payloads in telemetry. Delete user data across event stores, search and caches as required while maintaining a minimal lawful audit record. Never infer redistribution rights from identity, metadata licenses or identical audio. Separate catalog licensing, audio entitlement, lyrics rights, cover-art rights and source API terms.

## 9. Licensing and operational constraints

This is engineering guidance, not a legal opinion. Audit exact pinned revisions and transitive dependencies before incorporating code; linking, distributing and operating modified network services have different obligations. Independent reimplementation of public algorithms and schema ideas is preferable to copying copyleft code into a proprietary application. Preserve license notices for permissive dependencies. A service boundary is not by itself a guarantee of license compliance.

| Project/data | Observed license or status | Musicat implication |
|---|---|---|
| MusicBrainz server | GPL-2.0 family; see repository license | Use schema concepts and public data; review obligations before code reuse |
| MusicBrainz core data | CC0; supplementary data / live feed subject to other terms | Select data classes; review live feed and commercial API conditions |
| AcoustID server / library | MIT server; Chromaprint LGPL-2.1 family | Audit build and distribution; FFTW can change effective obligations |
| AcoustID database | fingerprint data CC BY-SA 3.0; MusicBrainz mapping CC0 per license page | Attribution/share-alike analysis before importing or redistributing fingerprint data |
| AcoustID hosted service | usage terms and commercial arrangements separate | Obtain appropriate commercial plan; observe current rate/key rules |
| ListenBrainz | GPL-2.0-or-later repository | Learn from architecture; review dataset privacy and terms separately |
| beets | MIT | Reusable matching ideas/code with required notice; independently calibrate |
| Navidrome | GPL-3.0 | Reference behavior, avoid unreviewed incorporation |
| Polaris | MIT | Permissive implementation reference |
| Nuclear | AGPL-3.0 | Review network-source obligations before copying/adapting code |
| Music Assistant, Picard, audfprint | exact relevant file/dependency licenses not fully verified here | No direct incorporation pending audit |
| Commercial provider catalogs, streams, lyrics | contractual and copyright restrictions independent of open-source client license | No bulk scraping, caching, downloading, fingerprint extraction or redistribution unless authorized |

MusicBrainz offers dumps for local indexing; distinguish core, derived and supplemental tables and commercial live replication arrangements. AcoustID's documented rate limit and upcoming key policy are operational constraints, not targets to evade. Prefer approved partner APIs and data feeds. Explicitly track rights flags and expiry in provider adapters. This report authorizes no acquisition or redistribution of audio or lyrics.

## 10. Validation plan and benchmark specification

### 10.1 Ground truth

Build a consented/licensed evaluation corpus, not a random sample of easy identical titles. Label pairs independently at work, recording, version, timeline and byte/decoded-audio levels: positive, negative or unknown. Capture actual provider IDs, release context, measured duration, version tags, provenance, rights scope and evidence used by reviewers. Disagreement gets adjudication or unknown, not forced truth. Split training/calibration/test by recording family and artist where possible to prevent near-duplicate leakage. Keep hard negatives heavily represented and report population-weighted metrics separately from adversarial metrics.

| Test family | Required examples |
|---|---|
| Exact asset and transcoding | same bytes; retagged container; same PCM; FLAC vs lossy; sample-rate conversion; silence padding |
| Versions | album vs radio edit, explicit vs clean, remaster, mono/stereo, remix, extended, instrumental, karaoke, alternate take |
| Performance | studio/live, different live dates, acoustic/Bedroom Session, covers, re-recordings, medleys |
| Metadata | typo, aliases, different scripts, reordered credits, same artist name, same title different artist, missing tags, incorrect ISRC |
| Releases | original/deluxe/compilation, regional editions, bonus tracks, reordered discs, hidden track, track count disagreement |
| Fingerprints | intro overlap, shared samples, short clips, truncated ending, offset, drift, pitch/speed change, identical early segment but different ending |
| Operations | provider repoints ID, MBID redirect, contradictory claims, timeout/rate limit, duplicate jobs, concurrent merge, rollback/split |
| Product | exact selected asset, failed source, repeated playlist entries, lyric timeline, listen reprojection, private session membership and unavailable sources |

Use Musicat's reported *Cowboys and Angels* 435-second album/edit pair and *1999* and *Ceilings* Bedroom Session/studio pairs as initial regression cases (not yet independently labeled). The previous lyrics handoff's 4/8 wrong-cut top result is a warning, not a generalizable error-rate estimate. Obtain audible alignment for first, middle and final phrases with documented timestamps. Add actual mastering pairs with equal duration; this is a key failure mode for metadata-only and robust fingerprint methods.

### 10.2 Metrics and provisional acceptance targets

Measure candidate recall@K, accepted precision, recall, false merge rate, abstention, top-two margin, calibration error, conflict and review rates, per-provider-pair confusion matrices, and latency/cost distributions. For exact playback measure wrong-asset/wrong-version substitutions, signed-link renewal behavior, unavailable correctness, and audible alignment. For lyrics measure timing residuals by segment, coverage and wrong-cut rate; for listening measure duplicate event count and reprojection consistency. Benchmark CPU/memory/index size per fingerprint and search/query load.

Proposed gates (not measured): no known wrong-version auto-accepts in adversarial regression; ≥99.9% accepted precision for automatic recording equivalence before broad rollout; stronger evidence and effectively zero tolerated observed wrong-cut substitutions for exact playback; 100% replay/idempotency and private-access negative tests. Set measurable local-search p95 and enrichment throughput targets after workload baseline; a suggested starting local-search p95 is 200 ms excluding network and external providers. Report confidence intervals, not just point estimates: zero observed failures in 3,000 independent representative accepted matches gives an approximate 95% upper failure bound of 0.1% (rule of three), not proof of safety. Correlated pairs reduce effective sample size. If coverage is low, preserve abstention rather than relaxing gates prematurely.

### 10.3 Experiments in order

1. Pin upstream revisions and inspect tests and license headers; record SHA, file path, function and line range for each adopted rule.
2. Compare identifier-only, metadata-only, beets-inspired weighted, Music Assistant-inspired version-aware, and evidence-gated approaches on the same corpus. Compare candidate generation separately from decisions.
3. Benchmark Chromaprint algorithms/configs with full and partial coverage; compare landmark matching where needed. Determine whether master discrimination requires other features (e.g. aligned waveform residual, loudness/dynamic-range evidence) and how transcodes affect them. No claim that any one fingerprint resolves masters.
4. Test release assignment against greedy per-track matching; inspect bonus tracks and ambiguous positions.
5. Run shadow-mode resolver on permitted real Musicat requests/uploads; record proposed mappings only, no production merges or playback changes.
6. Review disagreements, calibrate thresholds, rerun holdout; design operational review workflow before enabling automation.

## 11. Proposed rollout and engineering handoff

**Phase 0 — research closeout.** Confirm source pins, licenses, provider access, data retention and private opt-in. Obtain a labeled corpus and agreed product identity definitions. No migrations until approved.

**Phase 1 — additive catalog.** Design migration preserving every existing upload ID and playlist/request reference; add provider object, observation and evidence layers; seed identities only from verified existing links. Shadow projections and rollback plan. Keep old resolver unchanged. Migration report should distinguish imported records, unmapped records, conflicts and skipped private data.

**Phase 2 — candidate discovery.** Implement provider adapter contracts, normalization and identifiers, bounded candidate search and review interface; log explanations. Run shadow-mode against existing behavior. No destructive deduplication. Compare recall and false positives.

**Phase 3 — audio evidence.** Isolated fingerprint worker on authorized assets, algorithm-versioned observations, AcoustID integration only if permitted; measure duration, offsets and coverage. Adopt strict version/timeline rules only after test gates pass.

**Phase 4 — feature integration.** Start with search grouping, then stable playlist/source contracts, lyrics timeline validation, actual listen events and recommendations. Listen Together uses strict selected asset/version resolution and explicit incompatibility. Introduce changes behind feature flags with dual-read comparisons. Deprecate automatic alternative-source fallback only through an explicit product decision.

**Phase 5 — scale and governance.** Load tests, backup/restore and merge/split drills, operational moderation, rights enforcement, index rebuilds, retention and deletion tests; extract search/fingerprint/analytics services only where measurements justify it.

Deliverables for the next engineer: schema ADR, entity/relation invariants, provider adapter interface contract, candidate/decision API contract, test fixtures and ground-truth labels, matcher versioning and audit design, migration/rollback plan, rights matrix, review UX wireflow, and load-test plan. Proposed PR sequence should separate schema, read-only ingestion, shadow matching, review, and feature cutovers. Require approval before any production mutation. Keep this report in `docs/research/recording-identity.md`; implementation is deliberately outside this handoff.

### 11.1 Decisions requiring owner review

- Definition of exact playback: selected provider item, selected master, or decoded audio; recommended default is selected source plus known version, with byte/timeline evidence separately recorded.
- Whether remasters are separately selectable even if they share an MBID; recommended yes.
- Whether a user like attaches to a saved item or recording family; do not assume one universal semantic.
- Whether users can consent to cross-user fingerprint discovery and external enrichment; default private and off until policy exists.
- Acceptable review workload and auto-link precision targets; establish with corpus results.
- Rights and commercial budget for AcoustID, MusicBrainz data/replication, provider catalog APIs, lyrics and audio.
- Catalog-wide moderation roles, correction appeal, split handling and policy for disputed IDs.
- Whether Listen Together permits timeline-compatible alternate masterings or only the exact selected asset; recommended strict default with explicit compatible-source option if desired.

### 11.2 What not to build yet

Do not implement migrations, auto-merges, global audio deletion, provider scraping, bulk fingerprint jobs, new distributed services or production fallback changes based on this report alone. No source code changes, repository writes, deploys or upstream experiments were performed for this handoff. The architecture and numeric targets are recommendations, not approved decisions. Source review is targeted rather than exhaustive: no complete end-to-end source trace of Nuclear/Polaris playback, Picard matching, or upstream tests; no independent execution or fingerprint accuracy measurements. Source links below are moving branches, not immutable pins. These limitations must be resolved in the implementation-oriented review.

## 12. Source register

Inspected source paths are marked CODE in the findings; documentation is marked DOC. Links below point directly to upstream material. Branch heads may change; pin commit SHAs before borrowing any implementation. The project notes are supplied session reports, not independently verified repository state.

| ID | Upstream source / scope |
|---|---|
| MB1 | [MusicBrainz SQL schema](https://github.com/metabrainz/musicbrainz-server/blob/master/admin/sql/CreateTables.sql) |
| MB2 | [Recording data and merge implementation](https://github.com/metabrainz/musicbrainz-server/blob/master/lib/MusicBrainz/Server/Data/Recording.pm) |
| MB3 | [Catalog indexes](https://github.com/metabrainz/musicbrainz-server/blob/master/admin/sql/CreateIndexes.sql) |
| MB4 | [Recording semantics and duration](https://musicbrainz.org/doc/Recording) |
| MB5 | [Data license](https://musicbrainz.org/doc/About/Data_License), [database downloads](https://musicbrainz.org/doc/MusicBrainz_Database/Download), [API](https://musicbrainz.org/doc/MusicBrainz_API) |
| I1 | [IFPI ISRC FAQ](https://isrc.ifpi.org/faqs), [when to assign](https://isrc.ifpi.org/why-use-isrc/when-to-assign) |
| CP1 | [Chromaprint fingerprinter](https://github.com/acoustid/chromaprint/blob/master/src/fingerprinter.cpp) |
| CP2 | [Chromaprint fingerprint matcher](https://github.com/acoustid/chromaprint/blob/master/src/fingerprint_matcher.cpp) |
| CP3 | [Chromaprint README/build/license](https://github.com/acoustid/chromaprint) |
| AC1 | [AcoustID fingerprint preprocessing](https://github.com/acoustid/acoustid-server/blob/master/acoustid/fingerprint.py) |
| AC2 | [AcoustID database fingerprint search](https://github.com/acoustid/acoustid-server/blob/master/acoustid/data/fingerprint.py) |
| AC3 | [AcoustID fingerprint store client](https://github.com/acoustid/acoustid-server/blob/master/acoustid/fpstore.py) |
| AC4 | [AcoustID server repository and deployment caveats](https://github.com/acoustid/acoustid-server) |
| AC5 | [AcoustID web service conditions](https://acoustid.org/webservice) |
| AC6 | [AcoustID license](https://acoustid.org/license), [database downloads](https://acoustid.org/database) |
| AC7 | [MusicBrainz AcoustID linking](https://musicbrainz.org/doc/AcoustID) |
| LB1 | [Canonical mapping normalization](https://github.com/metabrainz/listenbrainz-server/blob/master/mbid_mapping/mapping/canonical_musicbrainz_data.py) |
| LB2 | [Canonical recording redirects](https://github.com/metabrainz/listenbrainz-server/blob/master/mbid_mapping/mapping/canonical_recording_redirect.py) |
| LB3 | [Canonical release redirects](https://github.com/metabrainz/listenbrainz-server/blob/master/mbid_mapping/mapping/canonical_recording_release_redirect.py) |
| LB4 | [MusicBrainz metadata cache](https://github.com/metabrainz/listenbrainz-server/blob/master/mbid_mapping/mapping/mb_metadata_cache.py) |
| LB5 | [Mapping documentation](https://listenbrainz.readthedocs.io/en/latest/developers/mapping.html) |
| LB6 | [Listen JSON format](https://listenbrainz.readthedocs.io/en/latest/users/json.html) |
| B1 | [beets distance functions](https://github.com/beetbox/beets/blob/master/beets/autotag/distance.py) |
| B2 | [beets default configuration](https://github.com/beetbox/beets/blob/master/beets/config_default.yaml) |
| B3 | [beets assignment and recommendations](https://github.com/beetbox/beets/blob/master/beets/autotag/match.py) |
| B4 | [beets fingerprint plugin](https://github.com/beetbox/beets/blob/master/beetsplug/chroma.py) |
| N1 | [Navidrome media file model](https://github.com/navidrome/navidrome/blob/master/model/mediafile.go) |
| N2 | [Navidrome metadata agent contract](https://github.com/navidrome/navidrome/blob/master/plugins/capabilities/metadata_agent.yaml) |
| N3 | [Navidrome matcher](https://github.com/navidrome/navidrome/blob/master/core/matcher/matcher.go) |
| P1 | [Polaris collection index](https://github.com/agersant/polaris/blob/master/src/app/index/collection.rs) |
| P2 | [Polaris index builder](https://github.com/agersant/polaris/blob/master/src/app/index.rs) |
| NU1 | [Nuclear provider registry](https://github.com/nukeop/nuclear/blob/master/packages/player/src/services/providersHost.ts) |
| MA1 | [Music Assistant track and album comparator](https://github.com/music-assistant/server/blob/dev/music_assistant/helpers/compare.py) |
| X1 | [Picard fingerprinting documentation](https://picard-docs.musicbrainz.org/en/latest/config/options_fingerprinting.html) |
| X2 | [audfprint offset-based matcher](https://github.com/dpwe/audfprint/blob/master/audfprint_match.py) |

Repository license references: [MusicBrainz server](https://github.com/metabrainz/musicbrainz-server), [ListenBrainz](https://github.com/metabrainz/listenbrainz-server), [beets](https://github.com/beetbox/beets), [Navidrome](https://github.com/navidrome/navidrome), [Polaris](https://github.com/agersant/polaris), [Nuclear](https://github.com/nukeop/nuclear), [Music Assistant](https://github.com/music-assistant/server), [Picard](https://github.com/metabrainz/picard), [audfprint](https://github.com/dpwe/audfprint).

Internal inputs: `Musicat-Engineering-Notes.md` (December 6, 2026; product direction, playback/extensibility and rollout); `Musicat-Lyrics-Research-and-Handoff.md` (December 6, 2026; local prototype, wrong-cut observations, rights and timing limitations). These inform compatibility and regression examples, not the upstream architecture comparison.
