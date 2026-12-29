## What's new

- In the **Schematic**, a channel can be an input and an output of the same
  node at once.
- Nodes you drag come in front of the others, with their wires and ports.
- A selected wire keeps its colour and gets a band of the highlight colour.
- One click on a node's go-in mark opens its group, Mesh Stack or material
  level. Double-clicking a node only expands it, and never opens anything.
- An open group's frame always holds the frames inside it, title included.
- The wires of nodegraph ports can be selected, bent, cut and deleted like
  any other wire.
- Wires in a Mesh Stack's graph and a tool preset's graph take elbows, as
  the rig's do: double-click to add or remove one, drag, Delete.
- A vector or colour port on a rig node opens with ▸ into a row per part,
  with its own value and dot. Linking X, Y and Z to the same parts of
  another port shows as one wire.
- A wire dragged out of a **+** menu starts at the port it will make on the
  node, and letting it go on empty space changes nothing. While you drag a
  wire, the nearest node keeps its **+** buttons shown, steps inside an
  unfolded Mesh Stack included.
- Expanded nodes have one row per channel, with its value in the middle.
  Drag the value or click it to type, right in the node. Only a value
  driven by a wire can't be changed there. Tool presets' graphs too.

- Deleting a wire leaves its ports on both nodes, until you click their ✕.
- Clicking a selection or falloff node in a Mesh Stack's graph shows its
  settings in Properties.

## Build log

- Node graph canvas rules, lots 1 to 8 of the implementation plan
  (Sylvain, 2026-12-26; #1283, branch ng-canvas-rules). The rules' wording
  is in PR #2649 (`docs/design/node-graph/`).
- Lot 1, NG-132 and NG-76b: `node_canvas/lift.rs`, `paint.rs` `BAND_EXTRA`.
- Lot 2, NG-17b: `rig_node_maps.rs`; `operandi.graph.map` takes `side:` with
  `as:none`.
- Lot 3, NG-76a, NG-153, NG-127f: `gesture.rs` `clicks`,
  `schematic_groups.rs` `refit`, `graph_group_arrange.rs`. The go-in mark
  opens on one click on the material board too (shared canvas).
- Lot 4, NG-130c: `graph_ports.rs` (`operandi.graph.ngPortUnfeed`),
  `schematic_ng_ports.rs`, `schematic_select.rs`, `schematic_elbows_ui.rs`.
- Lot 5, NG-130c and NG-135c: `node_canvas/elbow_edit.rs` (the gesture,
  shared), `rigging/stack_elbows.rs`, `preset_canvas.rs`; core
  `MeshStack::elbows` (scene feature `stack_elbows`), `ToolPreset::elbows`,
  `operandi.graph.wireElbows level:stack:<item>`.
- Lot 6, NG-178b and NG-178d: `schematic_menu_wire.rs`, `gesture.rs`
  `wire_near`, `stack_ports.rs` `StackPlus`.
- Lot 7, NG-90, NG-91, NG-94, NG-95: core `node_rows.rs`,
  `rig_schematic::Node::value_w`; app `node_canvas/value_cell.rs`,
  `rigging/value_cells.rs`. The canvas's "+" fan now stays up while the
  pointer is over a value cell.
- Tool presets' rows have the same cells: `rigging/preset_values.rs`. The
  popup stays on the row's port, for Exposed.
- Lot 8, NG-28, NG-29a..c, NG-120..123: core `rigging/composed_ports.rs`
  (`operandi.graph.split`, scene feature `split_ports`), app
  `rigging/split_ports.rs`.
- Decision (Sylvain, 2026-12-26): a whole wire on the rig is worked out
  from the three links between matching parts; nothing new is saved for
  it. So `operandi.graph.query` lists it as one wire `pos` to `pos`, and
  `operandi.rig.unwire port:{pos}` removes the three. Links a group port
  or a nodegraph port names by part stay separate.
- Lot 8 leaves out: opening a world matrix, the half-filled dot of NG-111
  and the row animation of NG-124. A Mesh Stack step has no composed
  values to open. `nodes/graph_components.rs` (the graph model, not used
  by the rig) still replaces instead of refusing.
- Lot 7 leaves out: the status light and mini-slider arrows of NG-95, a mesh output's
  polygon count, and rig piece nodes' values. A group's bank ports keep
  their whole label ("Sphere pos.Z"), where NG-94 shortens it.
- Sylvain's QA, 2026-12-27. NG-128c: `operandi.rig.unwire` maps the ports
  its wire leaves (`rig_node_maps.rs` `wire_ports`, `keep`), so every way
  of deleting a rig wire does. Taking a value off inside a stack's frame
  still removes its port (NG-288c). NG-287b: `stack_canvas.rs`
  `stack_input_clicked`. A stack's node dragged in its frame moves alone
  (`CanvasModel::moves_alone`); before, the frame came along when its mesh
  was selected. A drag refused by a port moves nothing, where it panned the
  page (every canvas). Port names and value cells stop growing at the size
  of a compact node's port labels.
- Not built: the expanded node is still one per session, not saved per page,
  and a compact Mesh Stack level has no double-click expand (NG-76a).
  Not hand-checked.
