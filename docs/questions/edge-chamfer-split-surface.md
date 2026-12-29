# Edge Chamfer where an unselected edge splits the surface

- **EBC-Q-SPL1 (open).** An unselected edge runs across a flat surface to the
  corner of two chamfered edges (a Boolean leaves such edges). Where does the
  corner's new point go? Not measured for Edge Chamfer; for Edge Bevel it
  stays on the edge (EB-CB-02). Operandi puts it where the two chamfers'
  sides cross, as in an unsplit polygon, since staying on the edge folded the
  corner over (issue #2227; `Strips::flat_mitre`, 2026-12-26).
- **EBC-Q-SPL2 (open).** The same corner where the surface bends at the
  unselected edge, or where two or more unselected edges reach it. Today each
  point stays on its edge, the Offset from one of the two chamfered edges.
- **EBC-Q-SPL3 (open).** The upright edges of a pocket whose floor has an
  inner ring of polygons, chamfered on their own. Each edge's end keeps its
  point on the floor (EBC-B3-06), and the polygons there fold back over
  themselves (8 edges for 4 corners). What does the reference make there?
