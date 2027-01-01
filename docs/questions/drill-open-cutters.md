# Drill cutters that stand edge-on or aren't closed

Rules: booleans/EDGE-ON-CUTTERS.md EOC-01..24 (2026-12-31).

- **EOC-Q01 (open).** What is inside an open Solid Drill cutter (EOC-22)?
  Until there is a rule, Core, Tunnel and Stencil ask for a closed one and
  point to Slice (`slicing/drill.rs` `solid_cutter`, 2026-12-31).
- **EOC-Q02 (open).** Axis Drill, a wall lying right on a side of the target,
  or ending exactly at one. Ours cuts that side along the wall's ends, as a
  closed cutter that touches a side does (`slicing/drill_open.rs` `Rims`,
  2026-12-31).
- **EOC-Q03 (open).** Front Face Only when edge-on walls reach several sides
  that face them, one behind the other: refused
  (`drill_open.rs` `front_sides_of_lines`, 2026-12-31).
- **EOC-Q04 (open).** Edge-on polygons that belong to a closed shape, such as
  the steps of a closed staircase. Ours uses only the shape's shadow, as
  before (`drill_open.rs` `edge_on_lines`, 2026-12-31).
