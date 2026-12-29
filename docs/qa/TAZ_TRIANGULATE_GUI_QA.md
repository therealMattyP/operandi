# CDT Triangulation: GUI check (branch taz-triangulate)

Use the QA build with its own data folder. Nothing here has been checked in
the running app yet; the core is covered by tests (`cdt_triangulate`,
`convex_partition`, `taz_kits_ui_tests::cdt_triangulation_runs_from_its_command_line`).

1. Make a plane, Polygons mode, select it. Geometry > Polygon > **CDT
   Triangulation...** opens a dialog with Type, Quad Rule, Maximum Edge
   Size, Scale, Size, Minimum Angle. Hover each: tooltips. With Type
   Constrained Delaunay only Quad Rule is active; with Conforming Delaunay
   Quad Rule greys out and the others come alive; Scale and Size swap with
   Maximum Edge Size.
2. **Constrained Delaunay**, each Quad Rule on a skewed quad (slide one
   corner sideways so the diagonals have different lengths): Split 1 to 3 and Split 2 to 4 cut different corners;
   Shortest/Longest Diagonal pick by length. Ctrl+Z undoes in one step.
3. Draw an L or a star with the Pen tool, **Constrained Delaunay**: only
   triangles over its own corners, no thin fan.
4. **Conforming Delaunay**, By Ratio 50%, Minimum Angle 20.7°: the plane
   fills with even triangles. Minimum Angle 30°: more, rounder triangles.
   By Length, Size 0.1 m: dense mesh. Size 0.001 m on a big plane: refused
   with "Maximum Edge Size is too small".
5. On a subdivided plane, select one polygon in the middle and run
   **Conforming Delaunay**: the neighbours take the new edge points (they
   become n-gons), no cracks when moving a new edge point.
6. **Convex Partitioning** on the L: two quads. On the star: the fewest
   convex pieces. On a convex polygon: nothing changes.
7. A UV-mapped plane after Conforming: the UVs stay continuous (no
   stretching across the new points).
8. Mesh Stack: Add Operator > Polygon > **CDT Triangulation**; change Type
   and the fields; the result updates.
9. Command line: `poly.cdt type:conforming edge:length edgeSize:0.1 angle:25`
   runs without the dialog; `poly.cdt` alone opens it with the last values.
