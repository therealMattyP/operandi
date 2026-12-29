## Build log

- `StoredGraph::flatten` (a Node Material's graph as Cycles nodes) is split
  into `nodes/node_graph_flatten.rs`, one function per step. No behaviour
  change; it leaves the function-size allowlist. Made ahead of the material
  graph drag speed work, which edits it (split when touched).
