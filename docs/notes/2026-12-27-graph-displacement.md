## What's new

- **Displacement inside a material graph** now follows the layer's **%** and
  masks, and keeps its fine detail in Cycles. Before, only the mesh's own
  points moved, and always by the full amount.

## Build log

- A graph's displacement counts by its layer's coverage, with the layers'
  own displacement under it, GST-05 in `docs/GRAPH_STACKING.md` (branch
  graph-displacement). `GraphStack::alone` and `over_displacement` build it as
  Cycles nodes; a single graph and stacked graphs share one path now
  (`RenderShader::compile_graph`). `displacement_op` tells the library to
  divide the mesh for a graph that moves it. No change to the library. Tests:
  `graph_displacement_tests.rs` in operandi-cycles, and
  `graph_stack_tests.rs` in core.
- The 3D view still doesn't draw a graph's displacement, and Hydra, USD and
  MaterialX export still leave it out.
