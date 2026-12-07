# Milestone 1: a build a friend can use without surprises

December 7, 2026. Proposed, not started.

## Goal

A friend signs in to a native build and uses it for an evening. Nothing installs Sonora, nothing
goes to a server they were not told about, every button they press does something, search behaves,
and a song that cannot play is explained. It is the [backlog](backlog.md)'s P0, items 1–7.

Home, radio and the account section (items 8–11) are Milestone 2. They matter more to how the app
feels, but a friend can listen with a random Home and a queue that ends. They cannot be asked to
run a build that might replace itself with Sonora.

## Slices

One pull request each, in this order. Each is small and does one thing.

| Slice | Backlog | What changes | Done when |
|---|---|---|---|
| 1a | 1 | The updater is off in Musicat builds: no release check, no update card, no update rows in Settings | A launch with networking logged makes no request to `api.github.com/repos/sonorahq`; Settings shows no update rows |
| 1b | 2 | Sonora's outbound services default off and hide for Musicat: official Sessions server, Discord cover upload, "Get Sonora", the install counter. The Discord provider button appears only for https links | A fresh profile, signed in to Musicat, with Discord presence turned on, sends nothing to `*.sonorahq.org` or `sonora-stats.nolight.dev` |
| 1c | 3 | A Settings switch, on by default, labelled with what it does: "Also search YouTube Music". Off keeps search inside Musicat. `docs/PRIVACY.md` describes Musicat | With the switch off, a search makes no YouTube request and the outside section is gone |
| 1d | 4 | A typed capability says which kinds a provider can save; artist, album and playlist hearts and the matching menu items hide when it cannot | Musicat shows a heart on tracks only; Subsonic and YouTube are unchanged |
| 1e | 5 | Search: reproduce the dropdown click that did not play, then fix it; results show a loading state until the Musicat listing answers; Browse is hidden when there is nothing to browse | Clicking a dropdown song plays it; a cold search never flashes "No matches"; no empty Browse heading |
| 1f | 6 | The failure toast stays while it offers an action, pauses while focused, and reads "… could not be played, skipped" | The toast stays until dismissed or acted on; a keyboard user can reach the button |
| 1g | 7 | Window title, tray, SMTC and media overlay, and taskbar say Musicat | The Windows media overlay and the tray tooltip read Musicat |

1d adds a capability under `music::features`. It needs care to stay a single typed question rather
than a per-screen flag, as AGENTS.md asks.

## Out of scope for this milestone

- The search engine, recording identity, synchronization and the backend: nothing in 1a–1g touches
  them. 1c only gates the existing outside search; 1e changes the search page, not how results are
  found.
- Renaming every Sonora string, the theme and the About page (items 13 and 14). 1g covers only the
  names that appear outside the window.

## How it is checked

- Each slice: `cargo fmt`, clippy on the crates it touches, and the tests next to the change.
- At the end: one full `cargo clippy --workspace --all-targets -- -D warnings` and test run, then a
  pass on a separate test profile against the local stack, checking each "done when" above. The
  network checks use the local stack's request log and a capture of outbound hosts.
- Builds and test runs wait until the search benchmark has finished on this machine, or run in CI.

## Branching

Code for this milestone builds on `musicat-search` (#9), which is stacked on #6 and #5. If those
are still open when work starts, the slices stack on #9 as well; each slice can be rebased onto
`main` once the stack merges, because none of them depends on the search work except 1c and 1e.

## Then

Milestone 2, the everyday loop: Musicat Home (8), client-side radio (9), save queue as playlist
(10) and the Musicat account section (11).
