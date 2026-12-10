# Security and data-integrity findings, December 7, 2026

Status: recorded at the owner's instruction of December 7. Read from code; nothing here was
exploited, deployed or changed in production. Fixes named below are on unmerged branches and need
the owner's review and an explicit deploy decision.

Priority: **P1** fix before Listen Together or the affected flow is offered more widely; **P2** fix
in the next reviewed migration or release; **P3** fix with the work that replaces the component.

| # | Priority | Finding | Where | Status |
|---|---|---|---|---|
| F1 | P1 | **Any Listen Together member can take over a room.** Every member may send any broadcast on the session topic: `state`, `command`, `handoff`. A member that broadcasts a `state` with a higher term becomes the host, and its queue and position become everyone's. There is no server authority, no revision and no host-only check. | Desktop `musicat/supabase/listen_together_sessions.sql` ("musicat-desktop: send" policy); `src/features/listen-together/engine/session.ts` (host election by term) | Open. Recorded, not fixed |
| F2 | P1 | **Membership revocation is delayed.** Leaving or ending a session changes the database, but Supabase Realtime caches a channel's authorization, so a removed member may keep receiving room events until it rejoins or its sign-in token refreshes. Desktop has no host kick at all, and `listen_end` may be called by **any** member, not only the host. | `listen_together_sessions.sql` (`listen_end`, "receive" policy); Realtime authorization caching per [listen-together.md](listen-together.md) section 3.4 | Open. Recorded, not fixed |
| F3 | P2 | **Private upload ids readable by every listener.** `track_removals` had `using (true)`, so any signed-in listener could read the ids of private uploads the owner deleted. Ids only, no titles. | music-app `supabase/schema.sql` (`track_removals`) | Fix prepared: music-app branch `track-removals-privacy`, migration `20261207130000`, not applied |
| F4 | P2 | **An owner's lyrics lock could be overwritten by the queue.** The worker read the choice, then wrote its own with an unconditional upsert carrying `locked: false`. Live in production (media v17). | music-app `supabase/functions/media/index.ts` | Fix prepared: music-app draft PR #3 (`lyrics-lock-guard`), migration `20261207120000`, not applied. Follow-ups (job-row lease check, attempts cap) are open |
| F5 | P2 | **The duplicate finder deletes uploads and rewrites history.** "Keep one copy" moved likes, playlist places and plays onto one upload, then deleted the others with their files, including possible different versions. | music-app `src/lib/duplicates.ts`; Desktop `musicatUpkeep.ts` (`keepMusicatCopy`); `merge_track_history` | Fix prepared: music-app branch `duplicates-non-destructive` (hide instead, merge revoked, migration `20261207140000`); Desktop local branch `musicat-duplicates-no-merge` (action removed). None deployed |
| F6 | P2 | **Native Listen Together defaults to a third party's server.** The session address defaults to `wss://sessions.sonorahq.org/ws`. | musicat-native `crates/state/src/listening/server.rs:10` | Owner decision December 7: native must not depend on Sonora's hosted sessions in production. Evaluate a Musicat-controlled deployment of Sonora Sessions (review on PR #13, `listen-together/sonora-sessions-review.md`) |
| F7 | P3 | **Legacy Tauri app rooms use public channels.** A room's id works as a credential. | music-app `src/hooks/useListenTogether.ts` | Open. Retire with the Tauri app |
| F8 | — | **Possible signed link in room events (unverified).** Musicat cover URLs sent in room events may be signed links. | Desktop `musicatHistory.ts:52-55`, `sessionTrack.ts` | To check before F1/F2 work |

## What the P1 fixes need, in order

1. Deny clients publishing `state` and `handoff`. Room state comes from the server (a database
   transaction plus a server-published broadcast), with a `revision` and a `membership_epoch`.
2. A host-only kick and end. `listen_end` checks the host.
3. On removal or end, rotate the topic (`room:{id}:{epoch}:{nonce}`), so a cached authorization
   for the old topic receives nothing new.
4. Measure the remaining delay. The [listen-together](listen-together.md) research's first
   milestone harness measures skew and revocation together.

These touch Desktop's live rooms. Per the owner's rule that Desktop changes are for immediate
correctness and security, F1 and F2 qualify; they still go through review before any release.
