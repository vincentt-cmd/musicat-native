# Musicat Ideas and Roadmap — archived draft

Historical December 6 snapshot; some decisions and deployment statuses have since changed. Extracted text from the original DOCX, not a new implementation report. The current roadmap is [docs/ROADMAP.md](../ROADMAP.md).


Musicat Ideas and Roadmap
Working draft
December 6, 2026
I want Musicat to feel like a personal music room I can share with friends. It should play the
exact recording I picked, make my library fun to browse, and show lyrics that stay with the
singing. I like Liner’s atmosphere and karaoke, and I want the customization and lightweight feel
that drew me to Sonora.

What using Musicat should feel like
- Home and discovery. Keep the dark charcoal and lavender palette, playable My Wave
    graphic, dotted mix cards, and a clear way back to the music. Try a warm, artwork-forward
    Record Room layout for albums and a denser Listening Desk layout for the queue.
- Make it mine. Explore themes, accent colors, artwork sizing, lyric typography, player
    density, and reduced motion. Start with a few distinctive presets and decide which settings
    deserve individual controls.
- Stay in the flow. Keep a consistent sidebar and player bar. Let me open Lyrics or Queue and
    return to the same search results. Give lyrics alternatives and timing offsets a home in the
    player menu.
- Know which recording I picked. Show Musicat library matches first. Let external results
    arrive separately. Make album, live, session, clean, and alternate edits easy to tell apart.
    Make a substitute recording a listener choice.
- Make sharing feel simple. Use Musicat sign-in and invites. Keep private uploads private.
    Use Listen Together and shared playlists to make the library social. Let a friend request a
    missing song from search and find the fulfilled request in their inbox.

Identity and release
- Branding. Refine the compact cat and headphones mark for the taskbar and the full-body art
    for sign-in. Keep domain and website ideas on the list for when the desktop experience is
    ready.
- Friends release. Verify invite redemption in a packaged build and play a shared track as a
    listener. Test playlists, likes, menus, Home, search, lyrics, stats, and the inbox along that
    path. Confirm which local Desktop changes are in the installer.

Lyrics coverage and timing
Musicat should expose one lyrics API. Show embedded lyrics or a fast LRCLIB answer on open,
then use the background worker to find a better-timed version or cover a miss. Keep provider
information available internally for debugging and review. The current Desktop direction keeps
the lyrics panel free of visible credits, with lrc.red’s reported exception documented separately.

Working state from the pilot
- Production. Media v17 runs LRCLIB, lrc.red, and KuGou. The pilot used manually queued
    jobs. The on-open queue action, upload trigger, backfill, and lyrics schedule are off. The
    LRCLIB cooldown and fallback on misses were deployed.
- Local work. Kuwo is wired behind a flag in the local build. In the 65-track comparison it
    added first lyrics for Coffee (Live in London) and finer timing on four tracks. It also changed
    Spin Again from questionable syllable timing to plain text. The Desktop refresh fix was
    committed locally.

How to increase coverage efficiently
- Share the work. Use one durable job per recording, raise its priority when someone opens
    Lyrics, and batch older uploads. Cache which providers answered, missed, or need a retry.
    Respect provider cooldowns and keep eligible work moving while a source is paused.
- Search selectively. Try strong identifiers like ISRC when available. Match title, artist,
    duration, and version before fetching large payloads. Run eligible background lookups
    concurrently within request limits. Stop asking for upgrades when a trustworthy fine-timed
    result is already present.
- Choose defensibly. Keep explicit word and syllable ends in TTML. Check completeness,
    machine timing, suspicious endings, and repeated timings. Distinguish instrumental, no lyrics
    found, provider trouble, and review. Preserve owner locks and let users see eligible upgrades
    without waiting for a stale cache to expire.
- Add sources that fill gaps. Finish the Kuwo evaluation. Next compare PetitLyrics on gaps
    such as Sun More Often, then test Unison and Spicy Lyrics for incremental gains. Keep
    LiriQo and Lrcmux as benchmarks and lookup references. Count shared upstream data once.
- Measure quality and cost. Keep the 65-track set as a repeatable baseline, then add broader
    language and recording coverage. Track exact matches, unique lyrics, audible timing
    improvements, wrong cuts, review load, time to first lyrics, and requests per useful result.

Desktop architecture
The open decision is whether to improve the current Electron client, move the existing web UI to
Tauri, or build a native Rust client. Musicat’s library and lyrics APIs give these options a
common backend.
- Electron. Keep the current React player and karaoke UI. Prototype the customization
    changes and profile the fullscreen visuals. This is the shortest route to testing whether the
    desktop experience feels right.
- Tauri. Try a small port that reuses React and TypeScript. Use the older Tauri app as a
    reference for desktop integration. Validate playback, media keys, tray behavior, sign-in, and
    packaging in the prototype.
- Native Rust and GPUI. Try a Sonora-inspired player slice with library browsing, playback,
    and lyrics against the same API. Estimate the work to rebuild the UI, karaoke renderer,
    accessibility, and platform integrations before committing to parity.
- Compare on the same device. Measure cold startup, total idle memory, time to first audio,
    and CPU during fullscreen lyrics. Test seeking and next-track transitions with the same
    tracks and theme settings.

Library, owner tools, and automation
- Keep the backend useful to any client. Use Supabase Auth and Postgres for identity, library
    state, and durable jobs. Keep originals, streaming copies, and covers on R2. Use signed
    playback URLs, stable upload IDs, and versioned lyrics responses.
- Put owner tools in Studio. Group upload and sharing, requests, lyrics review, duplicate
    management, backups, and maintenance under Settings → Studio. Keep catalog intake and
    restore usable through owner tools while installing the Desktop workflow.
- Close the request loop. A listener sends a request and sees Requested after the save. Use the
    existing request ID to link the right recording when it is added. Build on the catalog manager,
    cloud inbox, and Mornye import experiments where they fit. Review ambiguous recordings
    and make failed imports retryable.
- Make recovery routine. Verify mixed-source playlist migration and backup deployment
    before relying on them. Keep database backups and audio/cover backups available, and test
    restores and maintenance actions on disposable tracks.

Proposed order of work
1. Finish the Kuwo listening pass and decide what to do with Spin Again. Keep the 65-track
   comparison as the baseline.
2. Test automatic lyrics jobs locally. Upload an album, close Desktop, let the worker finish, and
   reopen to verify lyrics refresh. Include private opt-in, duplicates, and provider cooldowns.
3. Turn on automatic processing in a small production batch after the local test. Check what
   gets queued and served before expanding to the existing library.
4. Prototype a customizable Now Playing view and profile it. Use the measurements to decide
   whether a Tauri or native spike is worth pursuing.
5. Run the packaged friends-release checks. Verify sign-in, exact-track playback, and the
   request-to-inbox flow.

Decisions to make
- Which Sonora-inspired controls would I actually use every day?
- Which measurable change would make switching desktop stacks worth it?
- When should Musicat show plain text over plausible but unreliable karaoke timing?
- Which missing songs, languages, or alternate recordings should drive the next provider
    evaluation?
- Should the next release prioritize a more personal player, deeper lyrics coverage, or the full
    friend request flow?

New ideas
Idea and who it helps _________________________________________________
What it would feel like to use __________________________________________
Smallest way to try it _________________________________________________
What would make it worth keeping _______________________________________
Inputs for this draft include Musicat Engineering Notes, Musicat Lyrics Research and Handoff,
Desktop Design Directions, and the December 6 implementation reports. The sequence above is
a proposal. Deployment and build status reflect the reported checkpoints.
