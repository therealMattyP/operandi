# Straight Skeleton: GUI check (branch taz-skeleton)

Use the QA build with its own data folder. Nothing here has been checked in
the running app yet; the core is covered by tests (`straight_skeleton`,
`taz_kits_ui_tests::straight_skeleton_runs_from_its_command_line`).

1. Make a plane (any size), switch to Polygons mode, select its polygon.
   Geometry > Polygon > **Straight Skeleton...** opens a dialog with Mode,
   Maximum Height, Scale, Offset, Shift, Steps. Hover each: tooltips.
2. **Skeleton**, OK: the plane becomes four triangles meeting in the
   middle (a square) or two triangles and two trapezoids (a rectangle). The
   new polygons are selected. Ctrl+Z brings the plane back in one step.
3. **Roof**, Scale 100%, OK: a hip roof with 45° slopes. Undo, then
   Maximum Height 0.1 m: the roof is cut flat at 0.1 m with one cap polygon.
   Scale -100%: the roof points down.
4. **Inset**, Offset 0.1 m, Shift 0.05 m: a band round the edge and one
   inner polygon raised by 0.05 m. Try it on an L-shaped or star-shaped
   polygon (Pen tool): the band never overlaps itself; a thin neck splits
   the inner part into islands.
5. **Offset Copy**, Offset 0.3 m, Shift 0.3 m, Steps 3: the plane stays,
   three new rings of polygons stacked up like a step pyramid.
6. Select the top four polygons of a subdivided plane (a 2 × 2 patch in a
   bigger grid) and run **Roof**: only the patch changes, its border points
   stay put and the roof is joined to the grid without gaps.
7. A frame (a plane with a hole: select the ring of polygons round a
   deleted middle) in every mode: the hole stays open; a flat top round the
   hole is made of several polygons.
8. A tilted or upright piece (a cube's side polygon on its own after
   deleting the others): the result lies in that side's plane; Roof grows
   outward along its normal.
9. A whole closed cube with nothing selected: refused with "A closed piece
   has no outline; select an open part". Offset larger than the piece:
   refused with "Offset is wider than the piece".
10. Command line: `poly.skeleton mode:roof scale:50 height:0.2` runs without
    the dialog; `poly.skeleton` alone opens it with the last values.
11. Check UVs on a UV-mapped plane after Roof: new points get UVs blended
    from the original corners (approximate; note any visible stretching).
