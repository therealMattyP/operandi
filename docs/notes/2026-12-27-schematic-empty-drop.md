## What's new

- Items dragged from the **Items** list onto an empty **Schematic** now start a rig page with their nodes where you let go. A channel dropped there lands under the pointer too, instead of in the corner.

## Build log

- #2599: `schematic_empty_drops` (`rigging/schematic_item_drop.rs`) takes items and channels when no page exists. Items are one `operandi.rig.workspaceAdd` line, so one undo step. The empty Schematic's hint names dragging.
- Page views left from removed pages are forgotten at that drop, so a new page that gets an old id opens at the starting view and the nodes land under the pointer.
- Tests in `schematic_item_drop_tests.rs`: items, items no longer in the scene, and a channel, each on an empty Schematic, and a drop after undoing the first page.
