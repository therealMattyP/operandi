## What's new

- Scripts can group nodes in a material graph from a MaterialX file, open a
  group again, and rename groups and add, change or remove their ports
  (`operandi.graph.group`, `ungroup`, `groupRename`, `groupPortAdd`,
  `groupPortSet`, `groupPortRemove` with `level:mtlx:<graph id>`). Grouping
  and ungrouping keep the material's look.

## Build log

- Fourth step of editable material graphs: `nodes/graph_layer_groups.rs`. A
  group is a MaterialX `nodegraph` with its own port names (NG-311). Its
  ports follow NG-59: one input per outside output that is read, one output
  per member's output that is read outside.
- Ungrouping writes a group's colour space and picture folder on its nodes,
  so imported groups open up without changing either.
- Refused: a group inside a group (MaterialX has none), the surface or the
  material in a group, and a selection with a node between its members.
- Every MaterialX example is opened up and grouped in
  `graph_layer_groups_tests.rs`, comparing what Cycles is given.
- Not here: moving nodes into or out of an existing group (NG-218), and the
  Schematic's side.
