# Product progress

The newest entry is first. Each entry says what was done, how it was checked, and what is still
owed. Append; do not rewrite old entries.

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
