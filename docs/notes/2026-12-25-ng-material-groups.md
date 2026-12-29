## What's new

- On a Node Material graph, a group (a Blender group node or a MaterialX
  nodegraph) now shows as one closed group card. Double-click its go-in
  mark to see only the group's nodes; the trail and Ctrl+Up take you back
  out.

## Build log

- Plan 3.2 first part (#1399, NG-311a, branch ng-material-groups):
  `nodes/node_graph_scope.rs` builds each level of the read-only graph as
  a `StoredGraph` (nodegraphs folded into a card; inside, Group Input and
  Group Output nodes for crossing wires). Level address
  `mtlxgroup:<graph>-<step>…` (NG-360). Tests: `node_graph_scope_tests.rs`,
  `ng311a_a_double_click_on_a_group_cards_mark_asks_to_go_in`. Nothing
  saved changes. Saving board groups as MaterialX nodegraphs is still to
  do. Checked by hand on a Mac (Sylvain).
