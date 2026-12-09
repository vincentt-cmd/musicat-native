# Product progress

> **Archived December 9, 2026.** The product progress log of December 7, kept unchanged below this
> note. It no longer takes new entries: current goals and done criteria are in
> [docs/ROADMAP.md](../ROADMAP.md) ([musicat-native #60](https://github.com/vincentt-cmd/musicat-native/pull/60)), and pull request state is read from GitHub. The pull requests
> it tracks (#6, #9, #11, #12, #15–#18) were closed after musicat-native #25 (merged December 8)
> consolidated them.

The newest entry is first. Each entry says what was done, how it was checked, and what is still
owed. Append; do not rewrite old entries.

## December 7, 2026: radio open as #18; CI on #15, #16 and #17

### Done

- #18, Musicat radio (base #9), opened as a draft by the architecture/benchmark session. It adds
  `crates/musicat/src/radio.rs`, registers the feature in `lib.rs` and makes `every` in
  `collection.rs` pub(crate). It touches nothing in Home, state or views. That session reports
  `cargo test -p musicat` 21/21, clean fmt and clippy, and a pass against the local stack as owner
  and listener with every outside address blocked.
- #17 and #18 both add a `mod` line to `crates/musicat/src/lib.rs`. Whichever merges second keeps
  both lines and the radio registration line.
- GitHub Actions reran on #15 (`5636031e`), #16 (`f03d552e`) and #17 (`30f4fd33`) once the
  repository went public. Fmt, clippy and tests passed on all three; macOS jobs were skipped as
  usual.

### Owed after the search benchmark finishes

- Unchanged: local clippy and tests on #11, #12, #15, #16 and #17, and the test-profile passes
  listed in each PR.

## December 7, 2026: review follow-ups on #15 and #16; Home started

### Done

- #15 (queue):
  - A queue saved with no account goes only to the sign-in this computer kept. A fresh sign-in drops it.
  - Restored songs are checked with the account before anything shows.
  - Sign-out empties the in-memory queue, local files included.
  - Save as playlist reads the playlist back and reports full, partial, failed or unchecked results.
- #16 (account):
  - Sign-out is now local first, with the server revoke in the background.
  - Tokens are written to disk only while that same session is still the stored one.
  - Debug output of credentials is redacted.
  - The PR records the exact semantics: the refresh token is revoked at once; the access token stays valid until it expires.
- #17, Musicat Home (base #9): Recently played (from `plays`), Recently added (`tracks.created_at`) and From the library.

### Findings that need the owner

- Musicat playlists can't hold a song twice: `playlist_tracks` is keyed by (playlist_id, track_id). Saving a queue keeps each song once; keeping repeats needs a schema change.
- After sign-out, an already-issued access token stays usable until it expires: PostgREST and the media function's `getClaims` check only the signature and expiry. The window is the project's JWT expiry, which I haven't checked in production.
- The local stack's auth emulation revokes every token on logout, ignoring `scope`, and has no password change. Confirming #16 against real Supabase needs the owner to pick a project and a disposable account.
- Desktop's "Your mixes" is close to radio. Asked the radio session before building it.

### Owed after the search benchmark finishes

- Local clippy and tests on #11, #12, #15, #16 and #17, and the test-profile passes listed in each PR.

## December 7, 2026: Milestone 2 started

### Done

- #15, queue saving (base #9):
  - each account keeps its own saved queue, put aside on sign-out and returned on sign-in
  - a queue never carries over to another account
  - Save as playlist in the queue header saves the song playing and what is lined up after it
- #16, Musicat account section (base #9, separate so it can be reviewed alone):
  - Your account on Settings → Accounts: email and Change password (checks the current password first)
  - sign-out ends the session on Musicat's server too
- Radio (item 9) belongs to the architecture/benchmark session.

### Owed after the search benchmark finishes

- Local clippy and tests on #11, #12, #15 and #16.
- Test-profile passes for #15 (restart, account switch, save as playlist) and #16 (sign-out
  revokes, password change failures and success on a disposable account).

## December 7, 2026: Milestone 1 pull requests open

### Done

- #10: this documentation (docs only, base `main`).
- #11, release safety (base #9):
  - the updater and install counter are off
  - inherited services are off by default, and Sessions needs a server the listener sets
  - the Get Sonora button is gone from Discord
  - the YouTube Music search switch has disclosure
  - Musicat is the name outside the window and in app strings
  - PRIVACY.md is rewritten
  - an outbound audit is in `docs/product/outbound-audit.md`
- #12, functional reliability (base #9):
  - providers declare which kinds they save, and Musicat hides album, artist and shared-playlist hearts
  - the find-another-version failure toast lasts until it is closed or replaced
  - search says Searching… while loading
  - no empty Browse heading
  - Home stops retrying an empty feed
- Search dropdown playback: not reproduced (details in the [assessment](assessment.md)). It stays
  open; if it recurs, capture `sonora.log` and the network log right away.

### Not done in Milestone 1

- Pausing toast clocks on keyboard focus (item 6). Hover already pauses them.
- Saying "skipped" in the failure toast: after a failure, playback sometimes stops and sometimes
  repeats rather than skipping, so the wording stays neutral.

### Needs the owner

- A Musicat Discord application id. Until one exists, the Discord status uses Sonora's
  application, so Discord shows that name. The outbound audit in #11 (`docs/product/outbound-audit.md`) has details.

### Owed after the search benchmark finishes

- Local clippy and tests on #11 and #12. CI ran Linux lint and tests and Windows clippy.
- A test-profile pass on #12:
  - no heart on a Musicat album or artist
  - an unplayable song's toast stays up until closed
  - Searching… shows during a search
  - an empty page with a hint when the panel closes on a typed query

## December 7, 2026: backlog approved, Milestone 1 started

### Done

- Assessment, backlog and Milestone 1 written (`docs/product/`).
- The owner approved the direction with the decisions recorded in the
  [backlog](backlog.md#owner-decisions-december-7-2026).
- Milestone 1 regrouped into two pull requests: release safety, and functional reliability.

### Owed after the search benchmark finishes

Local builds and tests are paused while the benchmark runs on this machine. CI covers clippy and
tests in the meantime. Still to run locally:

- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` on each
  Milestone 1 branch.
- A pass on a separate test profile against the local stack for every "done when" in
  [Milestone 1](milestone-1.md), including the outbound-host capture.
