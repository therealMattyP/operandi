## What's new

- **Edge Bevel** and **Edge Chamfer** round off smoothly where three edges meet
  at a corner: no more small dent and spike in the middle with **Segments** 3
  or more.

## Build log

- Smooth corners (EBK-10..13, 16, 18, issue #2838, branch
  smooth-bevel-corners). `edges/edge_bevel_corner_surface.rs` places the points
  inside the patch that `corner_patch` lays out; polygons and rim are
  unchanged. Left as they were: mixed corners, a flat T, an unselected edge
  running into an Edge Bevel corner, four strips in the Default style, the
  other Mitering Styles, Square, Sharp and profiles
  (docs/questions/edge-bevel-smooth-corner.md). Tests:
  `edge_bevel_smooth_corner`, and with the private specs
  `edge_bevel_corner_measured` and the unit test beside the surface. Not
  hand-checked in the app.
