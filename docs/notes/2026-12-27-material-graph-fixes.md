## What's new

- **Export Material as MaterialX** writes the material you see when a group
  has more than one, and can export a group that holds only a MaterialX
  graph.
- Importing a MaterialX file keeps the values set on its node graphs. Some
  came in as 0 before.
- A Node Material at 0 % opacity no longer hides the one below it.
- A damaged MaterialX graph that loops back on itself no longer crashes
  Operandi.
- A MaterialX color with a fixed alpha keeps that alpha when its other
  parts are wired.

## Build log

- Five material graph bugs from an outside audit (branch
  material-graph-fixes). `materialx/export.rs` `covering_graph` and
  `material_x`: a second Material counts as left out, so the standard form
  is written; a graph that covers its group whole is written as it is. A
  partly see-through graph with no Material is still refused.
  `materialx/import.rs` `port_inner`: `interfacename` in a nodegraph.
  `shader_eval/fold.rs`: a Node Material of zero coverage is skipped.
  `materialx/cycles.rs` `graph_out` and `view.rs` `source`: loop checks.
  `cycles.rs` `Alpha`: a constant fourth channel. Tests in
  `materialx/tests.rs` and `nodes/node_material_tests.rs`. Not
  hand-checked, no renders compared.
