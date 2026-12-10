# 0006. Backend runtime: Supabase Edge Functions or a Fastify service

Status: Deferred. Recorded December 7, 2026.

## Context

The backend today is PostgREST over the database plus Supabase Edge Functions written in
TypeScript for Deno, in the `music-app` repository: `media` (playback authorisation, lyrics,
about 92 kB in one file), `tags`, `cover`, `popular` and `backup`. The long-term proposal names a
dedicated TypeScript service on Fastify.

## Options

| Option | For | Against |
|---|---|---|
| Keep Edge Functions | Already deployed, no server to run, same auth as the database | Execution limits; one large function file; Deno differs from Node in places |
| A Fastify service | Long-lived connections, ordinary Node tooling, room for streaming responses and in-process caches | A host to pay for, deploy, monitor and secure; a second place where access rules are enforced |

## Why it is deferred

No measurement shows Edge Functions failing a requirement. A move would be justified by
evidence such as requests hitting execution limits, cold starts that listeners notice, or a
feature that needs a long-lived process. None has been recorded.

## Trigger to reopen

A measured limit of that kind, or [0004](0004-library-search-engine.md) choosing an engine that
needs a signing or proxy service that Edge Functions cannot provide well.

## Until then

New endpoints are versioned and documented so a later move changes the host, not the contract.
The Tauri app and older Desktop builds keep working against the responses they use.
