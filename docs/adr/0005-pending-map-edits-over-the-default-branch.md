# Edits to a committed map are pending edits drawn over the default branch

Amended by [ADR 0006](0006-a-personal-map-inside-the-git-folder.md) for a project with a Personal map, which shows before the default branch's and is edited in place.

The map plotkeeper draws is the default branch's `system-map.json` whenever one is there; the checkout file and a pending PR's copy are read only when it is not (spec #306, "Single commit of truth"; `server/src/map.rs:228-232` at `e0eb281ac`). Fog and history measure that map. The first map onboarding spec adds edits after the first map: placing new folders, Update map's rewrites, and Rename, Merge into…, Split by subfolders and Leave off the map on a part. Written to the checkout, those edits would not show on a committed map until merged, since the default branch wins.

So edits to a committed map are **pending edits**: plotkeeper keeps them in its data folder per project, as an edit list over the default-branch commit they started from, and draws them over the default-branch map. A bar offers Open a PR, Write to checkout and Discard; Undo pops the list. Fog and history stay on the default branch. When the default branch's map changes, the edits replay on it, and an edit that no longer applies is dropped with a note (grilling of 2026-12-04, Q22).

## Considered Options

- **Pending edits drawn over the default branch** (chosen). Edits show at once, cost nothing to undo, and the map still measures the merged truth.
- **A draft PR per edit.** Rejected: a PR for every rename is heavy, and the edit shows only after merge.
- **The checkout file wins when it differs from the default branch.** Rejected: it reverses spec #306, and fog and history would follow uncommitted text, so any stray checkout file would change what the map measures.

## Consequences

- The map drawn can differ from the default branch's file while edits are pending; the bar always says so.
- Fog, history and laws never read pending edits.
- History (#1417) walks the local default branch when it holds `origin`'s tip, as fog has since #1377. The tracked map still comes from `origin`.
- Letting the checkout file win, or computing fog on pending edits, reverses this record and needs a new one.
