## Build log

- A MaterialX graph's text is read once per edit (J6 of the editable
  material graphs plan). `node_graph.rs` `MaterialXGraph` holds its saved
  text in a `Shared` and keeps the document, the Cycles nodes and the
  Schematic view read from it; every copy of the scene shares them, and an
  edit makes a new graph (`MaterialXGraph::with_source`). Before, one drag step
  read the graph for the layer check, the viewport, the picture list (twice,
  with every other graph in the scene) and the Schematic, which also read it
  again on every idle frame. Tests: `kept_readings_tests.rs`; numbers:
  `material_graph_drag_probe`.
- What each graph layer draws as in the 3D view is kept from one drag step
  to the next (`gpu_scene/graph_views.rs`), so a step works out only the
  graph it changed, not every graph in the scene. Looking for plain colours
  to share (`prepare_diffuse`) no longer works out graphs at all, and a mesh
  keeps its built geometry when its graph has the same view: before,
  changing a number in one graph built every mesh wearing a per-pixel
  graph again (`only_values_differ`, `ProgramTable::carried`). Tests:
  `graph_views_tests.rs`.
- Layers above a graph and graphs over graphs draw from the same kept views.
  A covered graph's surface is always compared in full (`same_fold`), since
  what is under or over it draws too.
