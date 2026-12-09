# Lyrics queue validation

December 7, 2026. Part 1 is done: a reading of the code. Part 2, the runtime tests, waits until
the search benchmark is idle, because the local real stack competes with timed runs for CPU.
Production is never used. Source: `music-app` branch `lyrics-candidates` (`cc618b8`),
`supabase/schema.sql` and `supabase/functions/media/index.ts`.

The question: does `lyrics_jobs` meet the research's durability rules (crash recovery, leases,
idempotent effects), so that record 0007's worker-host question needs reopening, or not?

## Part 1: what the code does

| Area | Read from code | Assessment |
|---|---|---|
| Claim | `claim_lyrics_jobs` is one `UPDATE … WHERE track_id IN (SELECT … FOR UPDATE SKIP LOCKED)`. It takes due `queued` jobs whose lease is empty or expired, sets a 300 s lease and the worker's name, and adds one to `attempts` | Atomic. Two runs never take the same live job |
| Worker name | `function-` plus 8 random hex characters, new for each run | Each run is distinguishable |
| Completion | The job row's final update filters on `lease_owner = worker` | A run whose lease was taken over cannot overwrite the job row. It does not notice that either: the update matching no row is not checked |
| Effects | Candidates: an upsert on `(track_id, provider, raw_hash)` that ignores duplicates. Lookups within a day are reused rather than asked again | Idempotent |
| Effects, unfenced | The `track_lyrics` upsert and the `tracks.lyrics` update do **not** check the lease | A run whose lease expired can still write the choice after another run took the job |
| Owner lock | The run reads `track_lyrics.locked` at the start. Its select path then upserts `locked: false` without checking the lock again. The review path does check (`.eq("locked", false)`) | **Suspected race:** an owner who locks a choice while a run is under way can have the lock undone. To be confirmed in part 2, case 5 |
| Lease length | 300 s for a batch of 5 jobs handled one after another, each with outside requests | If a batch outlasts 300 s, its later jobs' leases expire mid-run and another run may take them |
| Retries | Misses, errors and timing upgrades are each capped at 3, with backoff from an hour to 90 days | Bounded for jobs that finish |
| Poison jobs | `attempts` grows on every claim and is never capped | A job that crashes its run every time is claimed again forever |
| Crash recovery | A crashed run leaves its jobs leased. They become claimable when the lease expires | Recovers, after up to 300 s |

## Part 2: runtime tests (local real stack only)

Run when the benchmark is idle, against a database copy with fixture tracks and outside lyrics
providers stubbed (`/egress/block`, as in the lyrics fixture). Each case states what passes.

| # | Case | Passes when |
|---|---|---|
| 1 | Kill the worker mid-job, then run again after the lease expires | The job is taken again and finishes once. No duplicate candidates |
| 2 | Two runs at once on the same due jobs | Each job is taken by exactly one run |
| 3 | A run stalls past its lease while another takes the job; then the first writes | The stale run publishes **nothing**: no `track_lyrics`, `tracks.lyrics` or job-row change. Expected to fail today, from part 1 |
| 4 | A lost acknowledgement: the run's final update fails after its effects | A retry produces no duplicate candidates and the same choice |
| 5 | The owner locks a choice while a run is between its read and its upsert | The lock survives. Expected to fail, from part 1 |
| 6 | A job that always crashes its run | Attempts stop at a bound and the job is parked for review. Expected to fail today: no cap |
| 7 | A batch longer than 300 s | A job whose lease ran out mid-batch is published by at most one run: the one holding the live lease |
| 8 | The same job finished twice (a retry after a lost acknowledgement, case 4, run twice) | One choice and no duplicate candidates |

## What follows from it

- Cases 1, 2 and 4 passing would show the queue's core is sound and no new queue technology is
  needed (record 0007 stays deferred).
- Cases 3, 5, 6 and 7 are expected to show fixable gaps in `music-app`: fence effects by lease,
  re-check the lock in the upsert, cap attempts, and size the lease to the batch. Each fix is a
  reviewed change in `music-app`, not a new worker host. None is made here.
- The owner-lock race (case 5) is being fixed by another session on its own `music-app` branch,
  with regression tests. That fix is reviewed there. This document does not track it.

## Owner requirements, December 7

- **A worker whose lease has expired must not publish a result.** Every write that publishes
  (the choice, the stored lyrics, review marks, the job's outcome) checks the live lease in the
  same statement or transaction, and the worker learns whether it published.
- Owner overrides win: no worker write clears or replaces a locked choice.
- Retry attempts are bounded.
- Duplicate effects stay impossible: candidates remain idempotent.
- The tests above cover stale-worker fencing (3, 7), lease expiry (1, 7), duplicate effects (4, 8),
  owner overrides (5) and bounded attempts (6).

Coordination: the session fixing the lock race was sent these requirements on December 7, with a
suggested shape: one guarded publish that checks `lease_owner` and `leased_until > now()` together
with the writes. The runtime tests run against its branch on the local stack, after the benchmark.

## Status of the fix, December 7

The lock-race fix is on `music-app` branch `lyrics-lock-guard`, draft PR #3 in `music-app`
(base `lyrics-candidates`, tip `b422305`), from the other session. Read from code on that
branch:

- Choosing, flagging for review and clearing stored text now go through RPCs
  (`lyrics_worker_choose`, `lyrics_worker_flag_review`, `lyrics_worker_clear_stored`). Each checks
  `lease_owner = p_worker and leased_until > now()` in the same transaction as its writes. A
  choice is a compare-and-set on what the run read and never replaces a locked choice.
- **Still open against the owner's rule:** the job-row writes (the LRCLIB-cooldown requeue and the
  final outcome, `media/index.ts` lines 869 and 942 on that branch) check `lease_owner` only. A
  run whose lease expired, and whose job nobody else claimed, still records its outcome.
- **Not in the fix:** the attempts cap.
- **Follow-up written, December 7:** this session wrote it at the other session's request, on
  `music-app` branch `lyrics-worker-finish`, draft PR #4 (base `lyrics-lock-guard`, tip `620ee46`).
  It is stacked on #3 and kept separate so #3 stays limited to the lock race.
  - Both job-row writes go through `lyrics_worker_finish(p_track, p_worker, p_next jsonb)`, which
    writes only under `lease_owner = p_worker and leased_until > now()` and returns whether it did.
    `p_next` accepts only the fields a run decides; any other key is refused.
  - The retry bound counts stalls, not attempts, because `attempts` counts every claim, including
    normal requeues for misses, errors and timing upgrades, and the v2 answer and
    `prioritize_lyrics` both read it. A new `stalls` column counts claims of a job whose lease ran
    out, and a finished run resets it. After three runs in a row that didn't finish, the job is
    parked in `review` with the reason, so the check constraint doesn't change.
  - Migration `20261207150000` (one column, default 0; two functions) is not applied anywhere.
    Nine SQL cases and unit tests are written but not run.
  - With #4, cases 3, 6 and 7 are expected to pass. They are checked end to end after the benchmark.
  - Owner, December 7: the stalls counter and the provisional limit of three stalls in a row are
    approved, subject to testing. No further expansion.
  - Parked jobs stay inspectable: the owner can read `lyrics_jobs`, and parked rows have state
    `review` with `last_outcome` starting "stopped:". They can be retried by hand: set
    `state = 'queued', run_after = now()`. Parking resets `stalls` (`eda5dab`), so a single crash
    after a retry doesn't park the job again.
  - Outages, misses and timing upgrades end in finished runs, because every provider request times
    out after 8 to 10 s. They keep their own counters and waits and don't count as stalls (SQL case 10).
  - Known exception, for case 7 to measure: a run cut off mid-batch by the function's time limit
    leaves the jobs it never reached with a stall. If case 7 shows healthy jobs being parked, the
    smallest fix is to count a stall only for jobs a run actually started. That is not in #4.

Owner, December 7, later: keep #4 as it is and validate it. If the fault tests confirm that claimed
but unstarted jobs accumulate stalls, fix it, so that only jobs that began processing count a stall
from unfinished execution. The tests must also show that a prolonged provider outage can't park
healthy jobs, and that a manually retried job gets a fresh stall allowance. No other features in
this milestone. A retry interface belongs to the owner tools in the backlog (PR #14).

### Results, December 7 (local, between benchmark runs)

The other session ran #3's tests first: SQL 9/9, concurrency 3/3 (after a test fix, `4b59aac`) and
unit tests 5/5. #4's tests ran on separate throwaway databases, never at the same time as #3's:

| Test | Result |
|---|---|
| `lyrics_worker_finish.sql` | 11/11, on #4's schema and on #3's schema plus the migration |
| Mutation checks (the migration broken on purpose) | 7 of 7 caught |
| #3's SQL and concurrency tests on #4's schema | 9/9 and 3/3 |
| Unit tests and `deno check` | 8/8, clean |
| End-to-end fault cases: real PostgREST and media function, LRCLIB stubbed, no other network | 10/10 |

The end-to-end cases cover part 2's table:
- 1: killed mid-job.
- 2: two runs at once.
- 3: a stale run publishes nothing, including its job row.
- 4 and 8: finished twice, with no duplicates.
- 6: always crashing; parked, then retried by hand.
- 7: a batch cut off by a time limit.
- Two outage cases: failing fast over six runs, and hanging within the run's time.

**Confirmed and fixed:** counting a stall at claim time parked every job of a batch that was cut off
(5 of 5, though one had begun). Following the owner's instruction, `7365215` counts the stall when a
run begins a job (`lyrics_worker_start`, under its lease). After the fix, only the job that began is
parked. Outages, misses and timing upgrades never stall, and a manual retry gets a fresh allowance.
Case 5 (the owner's lock) is covered by #3's tests. #4 is now waiting for independent review.

### Order after the benchmark

1. #3 and #4: the SQL cases, the two-transaction concurrency test and the Deno unit tests, on the
   local stack.
2. The end-to-end fault cases 1 to 8 above, against #4.
3. Then the other approved experiments: PowerSync on Windows, the local Sonora Sessions prototype,
   and the wired and Bluetooth latency measurements.
4. Each completed PR goes to independent review before anything is merged or deployed.
- Its own tests (not yet run, waiting for the benchmark): nine deterministic SQL cases, a
  two-transaction concurrency test and unit tests. They cover the owner override and stale fencing
  at the RPC level, so part 2 here does not repeat them. Part 2 keeps the end-to-end cases (1, 2,
  4, 6, 7, 8) and checks case 3 and 7's job-row writes, against that branch.

