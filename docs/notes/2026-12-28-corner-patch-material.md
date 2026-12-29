## What's new

- Where three edges meet at a corner, the pieces that **Edge Bevel** and
  **Edge Chamfer** make there now take their materials from the polygons
  around the corner, each from the nearest one. Before, the whole corner
  took a single material. This is for Edge Chamfer with 2 or 3 **Segments**
  and Edge Bevel with 2 or 4.

## Build log

- Corners of three edges, the follow-up to #2750 (EBC-Q-MAT4, answered on
  #2753). `edges/edge_strip_side.rs` `add_patch`; `edge_bevel_junctions.rs`
  `patch_nearest` says which polygons each patch piece lies by. Part and
  polygon sets follow the material; shape, UVs and smoothing are unchanged.
- As before where it wasn't measured: Edge Chamfer with 4 or
  more Segments, Edge Bevel with 3, 5 or more, longer Edge Bevel runs into a
  corner, and the other Mitering Styles
  (`docs/questions/edge-bevel-strip-material.md`).
- Tests: `tests/edge_bevel_strip_material.rs`. Not hand-checked.
