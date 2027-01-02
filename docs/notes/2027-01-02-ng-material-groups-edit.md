## What's new

- **Group nodes in a material graph**: select two or more and press Ctrl+G
  (Cmd+G on a Mac), or right-click. Ctrl+Shift+G takes a group apart. The
  material looks the same either way.
- Rename a group and its ports, reorder them or remove them in the panel on the
  right. Inside a group, drop a wire on a column's empty part to add a port.

## Build log

- Node graph plan 3.2, the app side on Node Material graphs (#1399), on core's
  group edits. `rigging/material_groups.rs`, `rigging/material_group_panel.rs`
  and their tests; spec NG-311g.
- Groups are numbered in file order: `material_level.rs::follow_group` finds the
  open one again by name.
- Nothing new is saved and no command changes.
- Not built: moving nodes in and out of a group (NG-218), "+" slots on a closed
  card (NG-217), groups on a Material Group's board.
- Tried in the app by Sylvain (Mac).
