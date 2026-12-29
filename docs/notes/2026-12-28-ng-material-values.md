## What's new

- **Values in a Node Material's graph can be changed**, in its nodes and in
  the panel on the right, and the picture follows. Drag or type a number,
  click a colour's swatch for the color picker, or open a colour or a vector
  with **▸** to change one part. A drag is one undo step, and **Esc** puts
  the old value back.
- An input left at its default can be given a value in the panel on the
  right, and **Reset to Default** puts the default back.
- **Mac color picker**: dragging in the system **Colors** panel is now one
  undo step instead of one per colour passed, and it no longer gives colours
  below 0 or above 1. This applies to every color field.
- **Nodes of a Node Material's graph can be moved**, one or several at a
  time, and the graph is saved the way you arranged it. When a
  value added to a node makes it wider, the nodes after it move over.
- A **selected node** is drawn on top of all the others in every
  Schematic graph, with every wire connected to it.
- **Schematic tabs**: each open scene now has its own tabs, and each
  material tab shows its own material's name. Before, tabs left from one
  scene could open another scene's material, or nothing.

## Build log

- Moving is the first part of S3 (#2726; NG-311d): core's
  new `GraphEdit::Arrange`, sent with every node of the level so that what
  is drawn is what is saved. It also keeps each node's width
  (`operandi_width`, which `same_picture` ignores as it does places), so
  that `nodes/material_places.rs` moves others only after a node that has
  grown since.
- Each scene keeps its Schematic panels' tabs, levels and views
  (`SceneLevels` in `nodes/schematic_instances.rs`, swapped by
  `files/scenes.rs`); a scene opened in place of another starts afresh.
  Saving tabs with a scene is a separate question (#1283).

- Material graphs step S2 (#2725; NG-311c): `nodes/material_rows.rs` says
  what each row shows, `rigging/material_values.rs` draws the fields and runs
  core's `GraphEdit::SetValue` with a drag's `Start` and `Continue`, and
  `CancelGraphDrag` on Esc.
- `split_ports::arrow` and `colour_field::swatch` are shared pieces: the
  rig's ▸ and a colour's swatch without its numbers.
- A colour's row shows its swatch, an exception to NG-95 and NG-120
  (Sylvain, 2026-12-28).
- The Mac panel's Display P3 colours are clipped to 0 to 1 in
  `os_color.rs`; `follow_gesture` reads the mouse button from AppKit, since
  egui doesn't see presses in the panel.
