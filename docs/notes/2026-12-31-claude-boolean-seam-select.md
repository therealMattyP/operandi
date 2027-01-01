## What's new

- **Boolean Seam**, on the **Select** tab, selects the edges the latest Boolean
  or drill made, so you can bevel them right away.

## Build log

- Step 1 of Offset Cut (#928): BOOL-30 and DRILL-22 Intersecting Edges
  (`slicing/boolean_seam.rs`, `operandi.select.booleanSeam`). Stored under a
  reserved key in `edge_sets`, like UV seams, so it follows edits and needs no
  scene version. Where parts of one cutter only touched (the letter A) is no
  seam. LXO and LWO export leave it out. Tests: `boolean_seam.rs`.
  Not built: Polygons from Geometry, Polygons from Driver Surface. The button
  has no icon yet. Not hand-checked.
