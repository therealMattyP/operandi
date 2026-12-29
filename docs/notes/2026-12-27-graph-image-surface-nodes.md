## What's new

- Scripts can add pictures, a normal map and a surface to a material graph
  from a MaterialX file (`operandi.graph.add`; `operandi.graph.kinds` lists
  them).

## Build log

- J5b of the editable material graphs plan (branch
  graph-image-surface-nodes, on graph-structure-edits).
  `nodes/graph_add_list.rs` is the list of nodes that can be added to a Node
  Material's graph: the material board's list plus OpenPBR Surface, Image,
  Tiled Image and Normal Map. `starting_inputs` gives a new picture node its
  empty `file`. `graph_add_list_tests.rs` checks that every entry is a
  standard MaterialX node, draws in Cycles and the 3D view, and converts for
  Hydra (`materialx::graph_surface`) with nothing left out.
  `graph.add` and `graph.kinds` read this list. The Schematic's own menu is a
  separate step.
