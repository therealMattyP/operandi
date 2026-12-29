## What's new

- Give one **Node Material** layer its own copy of a graph it shares, with
  the command `operandi.nodeMaterial.makeUnique`. Editing it then leaves the
  other layers alone.
- A locked **Library** material no longer changes when the node graph it
  shares with another layer is edited.

## Build log

- J10 of the editable material graphs plan (branch make-graph-unique, on
  new-node-material-graph). `nodes/make_unique.rs`:
  `ShaderTreeEdit::MakeNodeGraphUnique`, `node_graph_users`,
  `node_graph_sharers` (for the Schematic's "shared by" line), and
  `check_locked_graphs`, called from `check_locks` so every Shader Tree edit
  is covered. Tests: `make_unique_tests.rs`. The Schematic's button is a
  separate step (S4).
