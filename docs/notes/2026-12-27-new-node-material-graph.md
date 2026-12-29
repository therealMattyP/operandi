## What's new

- A new **Node Material** layer starts with a working node graph: one grey
  surface node wired to the material output. Before, it was empty and
  showed nothing until you imported a graph.

## Build log

- J5a of the editable material graphs plan (branch new-node-material-graph).
  `nodes/new_graph.rs`: `ShaderTreeEdit::Add` gives a Node Material its own
  MaterialX graph with OpenPBR's default colour and roughness written out.
  A graph nobody edited goes with its last layer
  (`drop_unused_starting_graphs`), so adding and deleting a layer leaves the
  tree as it was. No new saved data: these are native 54 graph layers.
  `shader_layer_add` takes `node_material`. Tests: `new_graph_tests.rs`;
  Cycles and Hydra in `materialx_graph_tests.rs` and
  `kit_renderer_hydra_tests.rs` (Storm needs the built kit).
