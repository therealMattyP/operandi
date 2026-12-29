## What's new

- **Work Plane** with several edges selected now sits in the middle of them
  and lines up with them. It used to line up with the first two points, so
  it often came out crooked.
- With two edges that meet, the plane runs along the one you picked first.

## Build log

- #2667, spec WPE-1..5 (measured). New `transforms/workplane_edge_fit.rs`;
  edges of one polygon reuse `workplane_mesh_fit.rs`, fed only the picked
  edges. The pick order matters only for two edges that share a corner, and
  there it also decides which way the plane faces: `wp26_edges_...` expected
  it to face out of the mesh.
- Our own choices, where no rule was found: four parallel edges of a box
  (WPE-6), loose edges balanced round the origin (WPE-7), which way X points
  for loose edges (WPE-8), equal rectangles (WPE-9), and loose edges all on
  one line through the origin (as one edge).
- Several polygons are unchanged: on the reporter's mesh they already tilt
  about 7 degrees, as measured. Four or more points are unchanged too; the
  right rule isn't known.
- Tests: `wpe_...` in `tests/workplane_fit.rs`. Not hand-checked.
