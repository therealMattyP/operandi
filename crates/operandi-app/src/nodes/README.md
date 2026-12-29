# `nodes/`: node editor, graph editor and MaterialX UI (app)

The material level of the Schematic (editing a Material Group as nodes;
the Node View panel before One Schematic step 6, #1953), Node Materials
in the Shading tab, MaterialX import and export in the File menu, and the
animation graph editor (curves over time).

## Start here

- `schematic_editor.rs`: the one Schematic editor (One Schematic step
  5A): the bar over every Schematic panel (breadcrumb, Follow selection,
  New Window, Read only), the levels it shows (`rig`, `material:<id>`,
  `mtlx:<id>`), going in and out, and the `operandi.graph.*` commands.
  Every host (the docked Schematic, F12's window, extra windows) draws through `schematic_host`.
- `schematic_instances.rs`: several Schematic panels at once. The rig
  Schematic's and the material editors' state fields hold the *current*
  panel's state; the others are parked and swapped in while they draw.
  Entry points pick their panel here (`schematic_route_rig`,
  `schematic_route_material`).
- `schematic_level.rs`: what every Schematic level shares (plan 3.6,
  #2548): `LevelShell` (canvas state, view, selection, pointer, Fit All /
  Fit Selected, zoom, the toolbar's Fit and Select groups), `level_style`
  and `fit_bounds`. Tool presets and the Mesh Stack use it; materials and
  the rig move onto it step by step.
- `schematic_path.rs`: level addresses, breadcrumbs and per-page view
  memory (pure).
- `node_edit_ui.rs`: editing a node view: its state, menu, value cells
  and the commands its gestures end in.
- `node_board_canvas.rs`: the editable Node View board on the shared
  node canvas (`node_canvas/`), with its own style preset. It builds the
  canvas model from core's `Board` each frame, draws the value cells and
  padlocks itself (with each box, through `show_with_box_extras`, so a
  box above covers them), and turns canvas events into `BoardAction`s.
- `node_material_ui.rs`: Node Materials and the material level's body.
- `node_graph_canvas.rs`: a Material Group "As rendered", read only, on
  the shared node canvas (`node_canvas/`), with its own style preset.
- `material_level.rs`: a Node Material's graph as a Schematic level
  (`mtlx:` and `mtlxgroup:`, NG-311): the panel's state on it, and core's
  `mtlx_graph::build` laid out as boxes and wires; it
  is drawn by `rigging/material_canvas.rs`.
- `material_places.rs`: where its nodes sit, and the room made when one
  grows (NG-311d).
- `material_rows.rs`: the rows of a node there: ports, parts, and the value
  field of each unwired input (NG-311c).
- `node_selection.rs`: the selected nodes, for scripts and kits
  (`operandi.graph.selection`).
- `node_view_open.rs`: Window > Panels > Node View
  (Cmd+Shift+N): the docked Schematic at the material level.
- `materialx_ui.rs`: File > Import/Export MaterialX.
- `graph_editor.rs`: the graph editor (GE-01..93). It lives here because
  it is a node-style editor, though its data is in core's `anim/`.

## Testing

`node_board_canvas_tests.rs` (the board's look at three zooms and 37
scripted gestures through real egui input, recorded in
`node_board_canvas_shapes.txt` and `node_board_canvas_gestures.txt`;
rerun with `OPERANDI_RECORD_BOARD=1` only when the board is meant to
change), `node_edit_ui_tests.rs`, `node_graph_canvas_tests.rs` (the graph's
look is a recorded shape list, `node_graph_canvas_shapes.txt`; rerun with
`OPERANDI_RECORD_GRAPH_SHAPES=1` only when the look is meant to change),
`node_material_ui_tests.rs`,
`node_view_*_tests.rs`, `schematic_editor_tests.rs`,
`schematic_level_tests.rs`, `schematic_path_tests.rs`, `materialx_ui_tests.rs`,
`shader_layer_menu_tests.rs`.

## See also

[NODE_EDITING_PLAN.md](../../../../docs/NODE_EDITING_PLAN.md),
[MATERIALX_GRAPHS.md](../../../../docs/MATERIALX_GRAPHS.md).
