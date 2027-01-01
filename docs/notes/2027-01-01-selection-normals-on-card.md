## What's new

- **Show Selection Normals** no longer slows the view down with a big selection.

## Build log

- From 1,000 selected polygons up, the graphics card draws the dashed lines, with the
  painter the falloff's dots use (`viewport/falloff_marks_gpu.rs`, its new
  `Look::Dashed`). The lines are made on every core, and only when the selection, its
  meshes or their places change; turning the view sends nothing. Fewer lines, or no
  graphics card, are still painted as shapes.
- Tests: `viewport/selection_normals_tests.rs` compares the pictures with the shapes'.
