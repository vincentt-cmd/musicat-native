# 0007. Background workers backed by PostgreSQL

Status: Deferred for the worker's host. The queue itself is accepted. Recorded December 7, 2026.

## What is in force

Durable jobs live in PostgreSQL. `lyrics_jobs` holds one job per recording with a priority, a
lease and a retry time, and `pg_cron` with `pg_net` can call the function that works them.
Reported from the local lyrics prototype, not re-run: the worker finished jobs with Desktop
closed, merged duplicate requests, recovered after a lease expired and kept an owner's
correction.

## What is proposed

Dedicated worker processes, outside Edge Functions, that take jobs from the same tables.

## Why the host is deferred

The December 6 engineering notes set the condition: a standalone worker "when real measurements
show longer jobs need it". No such measurement exists. Production's automatic lyrics queue,
upload trigger and schedule were reported off on December 6, so there is no production load to
measure yet.

## Trigger to reopen

Jobs that exceed the scheduled function's time limit, a queue that falls behind, or work that
needs tools an Edge Function cannot run, such as audio analysis or imports.

## Constraints on any outcome

- Postgres stays the queue. No second queueing system without a new record.
- A search index kept outside Postgres ([0004](0004-library-search-engine.md)) would be fed by
  this queue, so its synchronisation cost belongs to that decision.
