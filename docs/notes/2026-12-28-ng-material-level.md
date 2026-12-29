## What's new

- A **Node Material's graph** in the Schematic now looks and navigates like
  a rig page: select several nodes with a box, a lasso or **Shift**/**Cmd**-click,
  and use **Fit All**, **Fit Selected** and the zoom in the toolbar. You can
  view it there but not change it yet.
- A group in a material graph shows its own input and output names, such as
  `amount` and `rough`, instead of the names of the nodes inside it.
- Selecting a node in a material graph lists all its values, with the ones
  left at their default under **Defaults**.

## Build log

- Node graph plan 3.6 step 2 (#2548; step S1 of the material graphs spec),
  view only: `nodes/material_level.rs` lays out core's `mtlx_graph::build` on
  the shared `LevelShell`, `rigging/material_canvas.rs` draws it.
  `node_graph_scope.rs`, the app's own reading of groups, is gone;
  `node_graph_canvas.rs` draws only a Material Group "As rendered".
- A node lists wired and set inputs only, and a group's card its own port
  names (NG-311b, NG-311a; Sylvain, 2026-12-28).
- `operandi.graph.selection` now gives a material graph's nodes by their
  query keys (`free:Mix`), inside groups too.
- The port columns inside a group (NG-272) wait for Jason's answer.
