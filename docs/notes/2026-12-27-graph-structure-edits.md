## What's new

- Scripts can change the shape of a material graph from a MaterialX file:
  add, delete and move nodes, and connect or disconnect wires, also to one
  part of a colour (`operandi.graph.add`, `delete`, `place`, `connect`,
  `disconnect` with `level:mtlx:<graph id>`). Moving a node doesn't restart
  a render.

## Build log

- Third step of editable material graphs: `nodes/graph_layer_wires.rs`.
  `operandi.graph.canConnect` on these graphs tries the wire on a copy, so
  it gives the edit's own answer.
- A wire to part of a port is an `extract` or `combine` node in the file.
  They are made and removed with the wire; connecting and disconnecting
  gives the same text back.
- MaterialX allows an input a value or a wire. A wired input keeps its own
  value as `operandi_value` (and its type as `operandi_type` when a number
  drives a colour), and has it again when the wire goes.
- A render compares graphs without positions and comments
  (`ShaderTree::same_picture`).
- The Schematic doesn't send these edits yet. Tests:
  `graph_layer_commands_tests.rs`, and every line on the examples page runs
  in `mtlx_graph_tests.rs`.
