# `rigging/`: rigging UI (app)

The Skeleton tool, the Pose tool, the Bind and influence dialogs, rig
user channels, Auto Rig guides in the view, live muscle wobble, the Rig
tab and the Schematic window. Core is
[`rigging/`](../../../operandi-core/src/rigging/README.md).

- `skeleton_tool_ui.rs`, `pose_tool_ui.rs`: the two drawing tools.
- `schematic_ui.rs`: the Schematic window (F12): toolbar, pages, popups,
  the channel picker and running its lines.
- `schematic_canvas.rs`: the Schematic's page on the shared node canvas
  (`node_canvas/`, One Schematic step 4), with its own style preset and
  navigation from the user's preset. It builds the canvas model from
  core's `PageView` each frame, draws the detail lines with each node
  (`show_with_box_extras`), and turns canvas events into the same
  `operandi.rig.*` lines as before.
- `stack_canvas.rs`: a mesh's Mesh Stack as a graph level (`stack:<id>`)
  on the Schematic panel, drawn on the shared node canvas from core's
  `stack_level` (node graph plan 4.1) with the Schematic's style; edits
  run `operandi.graph.*` lines.
- `stack_menu.rs`: the stack level's right-click menu (Freeze into the
  Base Mesh, NG-288; Stash, NG-288a; Go In, Unlink, Delete), running the Mesh Stack
  list's own lines.
- `character_rig_ui.rs`: Auto Rig in the view.
- `bind_dialog_ui.rs`, `influence_dialog_ui.rs`,
  `rig_user_channels_ui.rs`, `muscle_live_ui.rs`.
- Tests: `schematic_canvas_tests.rs` (the Schematic's look at three zooms
  and its scripted gestures through real egui input, recorded in
  `schematic_canvas_shapes.txt` and `schematic_canvas_gestures.txt`;
  rerun with `OPERANDI_RECORD_SCHEMATIC=1` only when the Schematic is meant
  to change), `schematic_lost_drag_tests.rs`, `schematic_kit_wire_tests.rs`,
  `schematic_helpers_tests.rs`,
  `skeleton_tool_tests.rs`, `rig_ui_tests.rs`, `rig_tab_tests.rs`
  (every Rig tab button names a command), `items_rig_tests.rs`.
