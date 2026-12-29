## What's new

- A Mesh Stack opened in its own Schematic tab shows its inputs in a column
  at the left edge and its outputs in one at the right edge, as inside a
  group. They replace the linked mesh and item boxes, and Result is always
  wired to the `mesh` output. A dashed wire means nothing outside is linked yet.
- Right-click the left column of a Mesh Stack tab to choose which item, and
  which of its channels, drives a step. You can also drag from a column's port
  to another step, or a step's output to the right column.
- Wiring a new source into a step value that already has one now replaces it,
  as on a rig page, instead of being refused.

## Build log

- Node graph NG-467 (Sylvain, 2026-12-27 and 28), mockup and app:
  `rigging/stack_columns.rs` (the columns), `rigging/stack_feed.rs` (the
  list), `Wire::dashed` on the shared canvas, `stack_values::outside` in core.
- The Add browser's Items folder and the linked item's menu are gone: item
  boxes are no longer drawn on the tab.
- Only wires that bring a link in take elbows: the others have no saved wire
  to hold them.
- A pinned box's banks hide the nodes behind them from the pointer, and a
  wire let go on a column counts where the open + list lies over it (the list
  turns see-through while a wire leaves it).
