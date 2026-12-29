## What's new

- **Layers above a material graph** now show. A material on top covers the
  graph, with its mask and **%**, and a picture or pattern on top changes just
  its own **Effect**. Two graphs mix instead of the top one always hiding the
  other. This works in the 3D view and in Cycles.

## Build log

- Layers above a graph cover it, GST-01 to GST-08 in
  `docs/GRAPH_STACKING.md` (branch layers-over-graphs; GST-Q01 is the
  maintainer's to answer). The layers fold once more over each graph's own
  values (`shader_eval/graph_layers.rs`), and what they change goes into the
  graph's inputs as one Cycles graph (`shader_eval/graph_stack.rs`,
  `Principled::stack`). `graph_view/leaves.rs` reads a graph's surfaces.
  A graph with nothing above keeps its old path. Tests: `graph_stack_tests.rs`
  in core and in operandi-cycles.
- Not built yet: Hydra, USD and MaterialX export still show the graph
  without the layers above it.
