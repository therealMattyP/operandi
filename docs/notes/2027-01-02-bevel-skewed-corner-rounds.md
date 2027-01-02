## What's new

- **Edge Bevel** makes a clean, round corner where three or more rounded
  edges meet at a slant. Before, the corner was pinched as soon as it wasn't
  perfectly square, even by a fraction of a degree.

## Build log

- Each strip's round at a corner of three or more strips turns about the
  point of its own edge that lies the Inset from the corner (EBK-19, worked
  out from the cases measured 2026-12-29), not about the old corner.
  `edges/edge_bevel_junctions.rs` `RowShape::corner_slide`. Tests:
  `rounds_at_a_slanted_corner_are_the_measured_ones`,
  `a_wall_leaning_a_little_changes_the_corner_a_little`
  (`tests/edge_bevel_smooth_corner.rs`). Also changes the Mesh Stack's Edge
  Bevel step, so saved scenes with such corners look different. Edge Chamfer,
  corners of two strips and corners where a side point slides along an
  unselected edge are as before. A picked profile is as before
  (EBK-Q06). Not hand-checked.
