## What's new

- Scripts can change values in a material graph from a MaterialX file:
  `operandi.graph.set level:mtlx:<graph id> port:free:Noise.amplitude
  value:{0.5,0.5,0.5}`, or `reset:true` for the default.

## Build log

- Second step of editable material graphs. `nodes/graph_layer_edit.rs` has
  the edits (`ShaderTreeEdit::Graph`), `materialx/declared.rs` finds what a
  node declares. An edit reaches every layer that uses the graph.
- A drag is `Gesture::Start` then `Continue`, one undo step;
  `CancelGraphDrag` puts the graph, Undo and Redo back as they were, also
  at the undo limit (`editor/graph_drag.rs`).
- An input with a wire is refused: MaterialX allows a value or a wire, not
  both. Blender-style graphs stay read only.
- `declared.rs` replaces the reader the typed levels had (`mtlx_graph.rs`),
  so both agree. A `standard_surface` now shows the defaults of its current
  version (base 1.0): the older version was picked because the newer one
  inherits its output.
- The Schematic doesn't send these edits yet. Tests:
  `graph_layer_edit_tests.rs`.
