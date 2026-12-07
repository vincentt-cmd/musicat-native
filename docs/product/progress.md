# Product progress

The newest entry is first. Each entry says what was done, how it was checked, and what is still
owed. Append; do not rewrite old entries.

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
