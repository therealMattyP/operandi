# Polygon Bevel: Auto Weld on a selection that isn't flat

- **PB-Q11 (open).** What does Auto Weld build when the new points of a
  selection that isn't flat meet, for example a loop of polygons round a box
  with an Inset of half its height or more? Until it's measured, Bevel
  refuses that Inset and leaves the mesh alone; below it, the loop bevels as
  with Auto Weld off (`polygons/bevel_weld.rs` `check_nothing_to_weld`,
  2026-12-27, #2679).
