# Musicat Native product docs

December 7, 2026. What the native client does for a Musicat listener today, what to build next and
in what order. Engineering decisions live in the architecture review (pull request #8); these
pages cover the product.

| Document | What it answers |
|---|---|
| [Assessment](assessment.md) | Area by area: what Sonora already does, what Musicat added, what is incomplete, broken or missing, and how it compares |
| [Backlog](backlog.md) | Every improvement, ranked by what a listener notices, with evidence and size |
| [Milestone 1](milestone-1.md) | The first milestone: a build a friend can use without surprises |
| [Progress](progress.md) | What has been done, how it was checked, and what is still owed |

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
