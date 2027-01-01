## What's new

- Adding polygons to a very big selection is faster, and so is dragging one.

## Build log

- The outlines of a big mesh's selected polygons are drawn by the graphics card from the
  wireframe it already holds (`gpu_scene/picked_strokes.rs`, `gpu/picked_wire.rs`). They
  were a second list with every selected polygon's sides, made and sent again whenever
  the selection changed or a selected polygon moved.
- Each stroke of the wire now says which of its two polygons are selected. A change to
  the selection rewrites only the strokes round the polygons that changed, and only the
  stretches of the wire with an outline in them are drawn a second time.
- Smaller meshes, meshes nobody is editing, and subdivision drawn as patches keep their
  list: their wire isn't kept in a form that can say it.
- The pictures are the ones the list drew, to one step of 255: `picked_strokes_tests.rs`.
