# Musicat Native product docs

> **Dated December 7, 2026; reconciled December 9.** These pages are the product assessment and
> backlog of December 7. They are not the current plan: goals, priorities and done criteria are in
> [docs/ROADMAP.md](../ROADMAP.md) ([musicat-native #60](https://github.com/vincentt-cmd/musicat-native/pull/60)). The assessment and the unbuilt backlog items
> stay here as evidence and as a source for later work; an item that is picked up moves into the
> roadmap rather than being tracked here.
> GitHub state checked December 9, 2026: musicat-native #25 (merged December 8) consolidated the
> pull requests this page plans or tracks (#6, #9, #11, #12, #15, #16, #17, #18 and #20), and those
> originals were closed. Whether each backlog item is fully done was not rechecked item by item.

December 7, 2026. What the native client does for a Musicat listener today, what to build next and
in what order. Engineering decisions live in the architecture review (pull request #8); these
pages cover the product.

| Document | What it answers |
|---|---|
| [Assessment](assessment.md) | Area by area: what Sonora already does, what Musicat added, what is incomplete, broken or missing, and how it compares |
| [Backlog](backlog.md) | Every improvement, ranked by what a listener notices, with evidence and size |
| [Milestone 1](https://github.com/vincentt-cmd/musicat-native/blob/566a595511697526fb501c4f0bdb3c0cfd6f7ac0/docs/product/milestone-1.md) | Archived (removed from the tree; link pinned to `566a595`): the first milestone, a build a friend can use without surprises |
| [Progress](https://github.com/vincentt-cmd/musicat-native/blob/566a595511697526fb501c4f0bdb3c0cfd6f7ac0/docs/product/progress.md) | Archived December 7 log (removed from the tree; link pinned to `566a595`): what was done, how it was checked, and what was still owed |
| [Stable baseline](baseline.md) | The installer and production backend kept as the baseline, December 7–8 |
| [Outbound audit](outbound-audit.md) | What the app and the server send to outside services |
| [Playlist external tracks migration](playlist-external-tracks-migration.md) | Review and December 8 rollout of the migration that lets playlists hold YouTube Music songs beside uploads |

## How this was assessed

- The code read is `musicat-search` at `66489e3`: Sonora `main` at `6961ec50` plus every Musicat
  commit (#5, #6 and #9). Paths in these pages are relative to that tree.
- It is a reading of the code. Nothing was built for this assessment, because the search
  benchmark was running on the same machine. The runtime observations come from the
  December 7 manual test of #9 on a separate test profile, and they say so where they appear.
- Musicat Desktop (the Electron app friends use today) was read on its `lyrics-native-timing`
  branch to learn what listeners would lose by switching.

## What is out of scope here

While their investigations are open, these pages do not propose changes to the search engine,
recording identity, synchronization or the backend architecture. Items that would need one of
them are listed in the backlog under **Parked** with the investigation they wait for.
