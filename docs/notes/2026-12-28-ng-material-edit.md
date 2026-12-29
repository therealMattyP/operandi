## What's new

- **Node Material graphs can be built in the Schematic.** Drag from port to
  port to wire nodes, drag a wire off an input to move or disconnect it, and
  cut or delete wires and nodes. A wire that doesn't fit says why.
- **Add nodes** with a right-click or **Tab**: on empty space, on a wire to
  put the node in the middle of it, or by dropping a new wire on empty space.
- **+ IN** on a node lists the inputs it doesn't show, to wire one or to add
  it to the node.
- **Arrange** lays out the selected nodes, or the whole graph.

## Build log

- Material graphs step S3 (#2726; NG-311e). Core has `GraphEdit::Steps`,
  several edits made together or not at all as one undo step, and
  `graph_layer_check.rs`, which answers what a wire may do with the edit's
  own rules (`Editing::check_wire`) from one reading of the graph.
- Each edit also saves the places the nodes are drawn at (`material_steps`),
  so nothing is laid out again around a change.
- A new node's width is measured on a copy of the graph before it is added,
  to make the right room for it and save it with its place.
- Arrange uses the rig's `flow_layout`.
- A tool preset's toolbar no longer shows a second, greyed Arrange button.
