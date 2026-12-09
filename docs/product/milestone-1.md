# Milestone 1: a build a friend can use without surprises

> **Dated December 7, 2026; reconciled December 9.** Its pull requests (#11 release safety, #12
> functional reliability) were closed after musicat-native #25 (merged December 8) consolidated
> them. Kept as the milestone's plan and acceptance criteria; current priorities are in
> [docs/ROADMAP.md](../ROADMAP.md) ([musicat-native #60](https://github.com/vincentt-cmd/musicat-native/pull/60)).

December 7, 2026. Approved by the owner on December 7, with the decisions recorded in the
[backlog](backlog.md#owner-decisions-december-7-2026). In progress; see [progress](progress.md).

## Goal

A friend signs in to a native build and uses it for an evening. Nothing installs Sonora, nothing
goes to a server they were not told about, every button they press does something, search behaves,
and a song that cannot play is explained. It is the backlog's P0, items 1–7.

Home, radio, queue saving and the account section (items 8–11) are Milestone 2. They matter more
to how the app feels, but a friend can listen with a random Home and a queue that ends. They cannot
be asked to run a build that might replace itself with Sonora.

## Pull requests

Related fixes are grouped, so the milestone is two pull requests.

### Release safety (items 1, 2, 3, 7 and the Discord part of 13)

| Change | Done when |
|---|---|
| Sonora's updater is disabled entirely: no release check, no update card, no update rows in Settings | A launch makes no request to `api.github.com/repos/sonorahq`; Settings shows no update rows |
| Sonora's outbound services default off: official Sessions server, Discord cover upload, the install counter. Every remaining Sonora endpoint, telemetry call and link is audited and listed in the pull request | A fresh profile signed in to Musicat sends nothing to `*.sonorahq.org` or `sonora-stats.nolight.dev` |
| Discord: no "Get Sonora" button, the default name is Musicat, the provider button appears only for https links | Presence shows no Sonora link and no `musicat://` button |
| "Also search YouTube Music" switch, on by default, persistent, with a line saying queries are sent to YouTube Music. Off keeps search inside Musicat. `docs/PRIVACY.md` describes Musicat | Superseded, no longer checked: since musicat-native `2c7facfa` YouTube Music search is always on with no switch ([backlog](backlog.md)). Originally: with the switch off, a search makes no YouTube request and the outside section is gone, and it stays off after a restart |
| Window title, tray, OS media overlay and taskbar say Musicat. Upstream attribution and license notices stay | The Windows media overlay and the tray tooltip read Musicat |

### Functional reliability (items 4, 5, 6)

| Change | Done when |
|---|---|
| A typed capability says which kinds a provider can save; artist, album and shared-playlist hearts and the matching menu items hide when it cannot | Musicat shows a heart on tracks and its own playlists only; other providers are unchanged |
| Search: the dropdown click that did not play is reproduced and fixed | Clicking a dropdown song plays it |
| Loading and empty states: search results wait for the Musicat listing instead of flashing "No matches"; no empty Browse heading; Home stops retrying an empty feed | A cold search never flashes "No matches"; nothing draws a heading over nothing |
| Actionable failure toasts stay until dismissed, acted on, or no longer relevant, and say the song was skipped | The toast stays while its button means something; a keyboard user can reach it |

## Out of scope

- The search engine, audio engine, recording identity, synchronization and the backend. The
  YouTube switch only gates the existing outside search; the search fixes change the page, not
  how results are found.
- Renaming every Sonora string inside pages, the theme and the About page (items 13 and 14).

## How it is checked

- Each pull request: `cargo fmt` locally; clippy and tests in CI while the search benchmark runs
  on this machine.
- After the benchmark: a full local `cargo clippy --workspace --all-targets -- -D warnings` and
  test run, then a pass on a separate test profile against the local stack checking every "done
  when" above. The network checks use the local stack's request log and a capture of outbound
  hosts. These owed checks are tracked in [progress](progress.md).

## Branching

Both pull requests build on `musicat-search` (#9), which is stacked on #6 and #5, and are
siblings of each other so either can be reviewed first.

## Then

Milestone 2, the everyday loop: Musicat Home (8), a basic client-side radio (9), queue management
and saving the queue as a playlist (10), and the Musicat account section (11).
