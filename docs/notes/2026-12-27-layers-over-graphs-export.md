## What's new

- Layers above a **Node Material** also cover it in Storm, Arnold and
  3Delight, and in USD and MaterialX export. Two graphs mix there too.

## Build log

- The stack of layers and graphs Cycles renders (`shader_eval::GraphStack`,
  GST-01 to GST-08) now goes into the standard MaterialX form too (branch
  layers-over-graphs-export). `tree::write_covered` writes its coverage and
  drivers, `from_cycles::output` the graph nodes a driver reads, and
  `tree_graph_layer::lay_over` its surface. A covered MaterialX graph is no
  longer exported alone (`export::covering_graph`, `cycles_mtlx`,
  `snapshot_network`). Tests: `tree_covered_tests.rs`. Displacement in a
  graph is still left out, with a note, as before.
