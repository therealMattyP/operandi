## What's new

- A link or node that follows an item's **world** or **local** position,
  rotation or scale shows the right value whichever link was added first.

## Build log

- `world.*` and `local.*` inputs (RG-63) wait for the links and modifiers
  that move the item, its parents and the targets they aim at
  (`rigging/channel_graph.rs` `placed_by`, branch rig-world-link-order).
  Before, a link on a child's `world.pos.X` read the old place when it was
  added before the link that moves the parent. Test:
  `rg63_matrix_outputs_dont_depend_on_the_order_links_were_added`. Not
  changed: `world.*` still doesn't see constraints (RG-Q13), and a loop
  through `world.*` still isn't detected. Not hand-checked in the app.
