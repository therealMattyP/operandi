## What's new

- **Bevel**, **Thicken**, **Edge Bevel**, **Edge Extrude**, **Vertex Bevel**
  and **Merge Vertices** work on meshes with modelling errors, such as an
  edge three polygons share or a polygon facing the wrong way. They used to
  refuse the whole mesh, however far away the error was.

## Build log

- #3109, BED-30..72. Bevel with Group Polygons on folds round a shared edge
  (`bevel_hinge.rs`); Edge Bevel, Edge Extrude and Vertex Bevel take the third
  polygon off the picked point, run as usual and join it on again
  (`bad_edge_work.rs`), and which two polygons get the strip follows BED-53.
  Our own rules: with two of the three polygons picked, Bevel puts the shared
  point where the moved polygons meet (BED-39); Edge Bevel's end pieces have a clean outline
  (BED-57); a picked edge between polygons facing opposite ways is refused
  with a message (BED-71), where the reference leaves holes; beside such an
  edge the new polygons face the way most do (BED-72). Tests:
  `tools_near_bad_edges.rs`. Not hand-checked. Not measured, so refused:
  `docs/questions/tools-near-bad-edges.md`.
