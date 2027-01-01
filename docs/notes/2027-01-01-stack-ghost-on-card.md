## What's new

- **Ghosted Mesh Drawing** set to **Shade** now fills a Mesh Stack's whole result. It
  used to leave out everything past the first 100,000 polygons.

## Build log

- From 1,000 polygons up, the graphics card fills the ghost, with the painter the
  falloff's dots use (`viewport/falloff_marks_gpu.rs`, its new `Look::Filled`).
  Turning the view sends nothing. Each triangle carries the way its whole polygon
  faces, so the card leaves out the ones that face away, as before. Fewer polygons are
  still filled as one shape, and so are up to 100,000 where there is no graphics card.
- A polygon that reaches behind the eye used to be left out whole. On the card only its
  triangles that do are.
- Tests: `stack_ghost_tests.rs` compares the pictures with the shape's.
