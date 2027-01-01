# Modeling tools where three polygons share an edge

The rules BED-30..72 cover Bevel, Thicken, Edge Bevel, Edge Extrude, Vertex
Bevel and Merge Vertices. What they don't say is refused with a message, and
the mesh stays as it was.

- **BED-Q01 (open).** Edge Chamfer on a mesh with such an edge, or with
  neighbours facing opposite ways. Refused (`edge_bevel.rs`).
- **BED-Q02 (open).** Smooth Shift without Thicken, the same. Refused
  (`smooth_shift.rs`).
- **BED-Q03 (open).** Edge Bevel, Edge Extrude and Vertex Bevel at an edge
  where each of the three polygons has others beside it at the picked point,
  or that four or more polygons share, or where all of them run along it the
  same way (no strip is made there, BED-54). Refused (`bad_edge_work.rs`).
- **BED-Q04 (open).** More Segments, rounding, Square, Sharp, a Profile or
  Mitering Offset at such an edge, for Bevel with Group Polygons on, Edge
  Bevel and Vertex Bevel. Refused.
- **BED-Q05 (open).** Which end of the fold gets the triangle that Thicken
  adds between two picked polygons (BED-41 says one end). Ours puts it at the
  end the measured mesh has it (`smooth_shift.rs`).
- **BED-Q06 (open).** The other tools that change polygons at a point, such
  as Vertex Extrude, still refuse the whole mesh.
- **BED-Q07 (open).** An edge three polygons share right beside one whose
  polygons face opposite ways. Refused.

Measured, but not built: Edge Bevel and Edge Extrude at such an edge where the
mesh also has an open edge at the same point (the cases named "bent" in the
measured set). Refused with the same message as BED-Q03.
