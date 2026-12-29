## What's new

- **Edge Bevel** and **Edge Chamfer** no longer leave one odd polygon with
  another material in the rim of a cylinder. The whole rim now takes the
  cap's material. With more **Segments**, half of the rows take each side's.

## Build log

- #2750. Each strip copied the polygon left of its edge, read from the lower
  point number to the higher, so the side flipped where a loop's numbers wrap
  round. New `edges/edge_strip_side.rs` has the measured rules (EBC-Q-MAT1):
  they go by the polygons' order in the mesh's list. Part and polygon sets
  follow the material; UVs and smoothing are unchanged.
- Cases that weren't measured are as before, Mesh Stack steps included:
  `docs/questions/edge-bevel-strip-material.md`.
- Tests: `tests/edge_bevel_strip_material.rs`. Not hand-checked.
