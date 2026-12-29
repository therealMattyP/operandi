# `nodes/`: node materials and the node view (core)

Node graphs as a shader-tree layer (the Node Material layer), the shared
node-graph JSON format, and the data behind the Node View panel: a
Material Group drawn as boxes and wires that can be edited.

## Start here

- `node_graph.rs`: node graphs for the Node Material layer;
  `node_graph_flatten.rs` turns one into Cycles nodes.
- `node_material.rs`: that layer in the shader tree.
- `node_graph_reader.rs`: the shared `operandi-node-graph` JSON (written
  by an outside exporter in `tools/blender-export/`).
- `node_view.rs`, `node_view_board.rs`: node editing, and a Material
  Group's layers as boxes and wires.
- `node_view_commands.rs`: every node-view gesture as a command line.
- `node_view_settings.rs`: which texture-layer settings a wire can drive.
- `graph_model.rs` (with `graph_keys.rs`, `graph_types.rs`,
  `graph_components.rs` for component wires): the shared
  node graph model every domain builds its graph from
  (docs/design/node-graph, page 02): keys, node roles, port maps, typed
  ports and the refusal checks. Plain data, no UI.
- `graph_view.rs`: a node graph's surface as viewport channels.
- `material_graph.rs`: a Material Group's board on the graph model
  (keys `layer:`, `mix:`, `level:output`, `free:<name>`; typed ports), and
  `material_graph_query.rs`: the `operandi.graph.*` reading commands on a
  material level (#1398).
- `graph_layer_edit.rs`: edits of a Node Material's own MaterialX graph
  (`ShaderTreeEdit::Graph`): values, checked against what the
  nodes declare, with a reason for each refusal. A drag sends
  `Gesture::Start`, then `Continue`, and `CancelGraphDrag` on Escape
  (`../editor/graph_drag.rs`). `graph_layer_wires.rs` has the edits that
  change its shape: wires (and what may connect), new and deleted nodes,
  places, and `graph_layer_check.rs` says what a wire may do without
  changing anything. `graph_layer_commands.rs` is the same for scripts
  (`operandi.graph.set level:mtlx:<id>`) and answers `canConnect`.
  `graph_layer_groups.rs` has the ones that make, change and open groups,
  which are MaterialX node graphs.
- `mtlx_graph.rs`: a Node Material's graph on the graph model (levels
  `mtlx:<id>` and `mtlxgroup:<id>-n<k>`): typed ports, own values, places,
  why it can't be edited, and the real node behind each part wire.
  `mtlx_graph_query.rs`: the reading commands on it. Worked examples:
  [material-graph-examples.md](../../../../docs/design/node-graph/material-graph-examples.md)
  (its answers are checked by `mtlx_graph_tests.rs`).
- `material_parts.rs`: part wires on a Material Group's board (plan 3.3,
  NG-270): a colour, UV or vector port splits into r g b (a), u v,
  x y z (w); a wire end names a part after a dot (`fg.r`,
  `diffuse_color.g`, `out.x`). When the board becomes MaterialX the part
  wires go through `extract` and `combine2/3/4` nodes (undriven parts keep
  the input's own value). Tests in `material_parts_tests.rs`.
- `material_values.rs`: the shared value nodes (Math, Clamp, Linear
  Blend, Switch) on a Material Group's board, saved as MaterialX float
  nodes and read back as the shared ones, with the rig's port names
  (NG-271).
- `kit_links.rs`: kit node layers and the wires between kit layers'
  ports on the material board (#1412).

## Testing

Unit tests in this folder (`*_tests.rs`): `cargo test --locked --workspace -- nodes::`
(the graph model alone: `-- graph_model::`).

## See also

[NODE_EDITING_PLAN.md](../../../../docs/NODE_EDITING_PLAN.md),
[MATERIALX_GRAPHS.md](../../../../docs/MATERIALX_GRAPHS.md). The panels are
in the app's [`nodes/`](../../../operandi-app/src/nodes/README.md).
