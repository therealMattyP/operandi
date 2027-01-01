## What's new

- **Symmetry**'s squares on points that have no twin now show on every such
  point. They used to stop after the first 10,000.

## Build log

- From 1,000 points up, the graphics card draws the squares, with the painter the
  falloff's dots use (`viewport/falloff_marks_gpu.rs`, its new `Look::Squares`).
  Turning the view sends nothing. Fewer are still painted as shapes, and so are up to
  10,000 where there is no graphics card. The code moved from `view_overlays.rs` to
  `viewport/unpaired_points.rs`.
- Letting go of one display's lists on the card no longer drops another's.
- Tests: `unpaired_points_tests.rs` compares the pictures with the shapes'.
