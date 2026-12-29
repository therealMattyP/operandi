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
- `value_cells.rs`: the value column of expanded nodes on the rig, the
  Mesh Stack level and unfolded stacks (NG-95): which channel each row
  edits, and the Channels list's command for it. The cell itself is
  `node_canvas/value_cell.rs`.
- `material_add.rs`: new nodes on a Node Material's graph (NG-311e, #2726): the Add browser on empty space, from a wire and into a wire
- `material_arrange.rs`: Arrange on that graph (NG-212)
- `material_canvas.rs`: a Node Material's graph as a graph level (plan 3.6 step 2): its body, side panel, gestures and going into groups; `nodes/material_level.rs` reads and lays it out
- `material_inputs.rs`: the list a node's + IN opens on that graph (NG-115, NG-178)
- `material_values.rs`: that graph's values (NG-311c, #2725), edited in its nodes and in the side panel; `nodes/material_rows.rs` says what each row shows
- `material_wires.rs`: wiring, replacing, cutting and deleting on that graph; what fits is core's `WireCheck`
- `preset_canvas.rs`: a tool preset as a graph level (`preset:<id>`, plan 5.2): the chain Tool → layers → Preset, edited and undone like the Tool Presets form
- `preset_values.rs`: the value cells of a preset's rows (NG-95).
- `stack_canvas.rs`: a mesh's Mesh Stack as a graph level (`stack:<id>`)
  on the Schematic panel, drawn on the shared node canvas from core's
  `stack_level` (node graph plan 4.1) with the Schematic's style; edits
  run `operandi.graph.*` lines.
- `stack_columns.rs`: the stack tab's port columns at the canvas's edges,
  in place of the items that feed it (NG-467): their ports, wires, drops,
  hints and go-in marks.
- `stack_feed.rs`: the list of what can feed a step, opened from the left
  column (NG-467): item, channel, then the step value when none is known.
- `split_ports.rs`: composed ports on the rig's nodes (NG-120..123): the
  ▸ / ▾ arrow, faded dots under a whole wire, and part wires gathered on
  a closed port with their badge. The rules are core's
  `rigging/composed_ports.rs`.
- `stack_elbows.rs`: wire elbows on the stack level and in unfolded
  stacks, saved with the stack (NG-130c, NG-135c). The gestures are
  `node_canvas/elbow_edit.rs`, shared with the rig and presets.
- `schematic_tool_aside.rs`: a tool left on in the viewport is set aside
  while a graph gesture's lines run, then starts again (UIC-307).
- `stack_ports.rs`: value ports on the stack level (plans 4.10, 6.1;
  NG-288b..288d): + IN / + OUT on steps, the channel
  menu scoped to a step's values, a wire let go on "+", the ✕.
- `stack_menu.rs`: the stack level's right-click menu (Freeze into the
  Base Mesh, NG-288; Stash, NG-288a; Unlink, Delete), running the Mesh Stack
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
