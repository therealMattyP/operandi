# Which polygon Edge Bevel and Edge Chamfer copy their material from (#2750)

The new polygons take material, part and polygon sets from one old polygon
(`edges/edge_strip_side.rs`). Until a case is measured they take the polygon
that runs along the edge from its lower point number to its higher one, and a
piece that closes a corner takes the first polygon there.

- **EBC-Q-MAT1 (answered 2026-12-28, 637 cases, on PR #2753).** Only the
  polygons' places in the mesh's list count.
  - Edge Bevel, one row, closed loop: the side across from the lowest polygon
    with an edge on the loop.
  - Edge Bevel, one row, open run: the lowest polygon's first beveled edge, in
    its own order, starts the run. That edge and the ones after it, the way
    the polygon runs, copy the side across; the ones before it copy the
    polygon's own side. A piece at an end in the middle of a wall copies the
    lower polygon beside the last edge.
  - Edge Bevel, one row, one corner of three beveled edges: the piece copies
    the lowest of the three polygons, each strip its higher one.
  - Edge Chamfer, one row: each edge its higher polygon.
  - More rows: half the rows copy each side, each half the polygon it
    touches. Edge Chamfer's middle row (3 or 5 rows) copies the lower.
- **EBC-Q-MAT2 (open) Not measured, as before.** Joined corners such as a
  whole cube in Edge Bevel, more than three beveled edges at a point, open
  mesh borders, Edge Chamfer with a profile, Mesh Stack steps, and smoothing.
- **EBC-Q-MAT3 (answered 2026-12-28, on PR #2753).** Edge Bevel never has a
  middle row in the reference: Round Level gives 1, 2, 4 or 6 rows. Our Edge
  Bevel counts in Segments, which can be odd: its middle row is as before.
- **EBC-Q-MAT4 (answered 2026-12-28, on PR #2753). Corners of three edges**
  between three polygons.
  - Edge Chamfer's strips follow the rules above there too.
  - Edge Chamfer, one row: go round the lowest of the three polygons, in its
    own order. The patch copies the polygon across the edge that arrives at
    the corner.
  - Edge Chamfer, 2 or 3 segments: each patch piece copies the nearest
    polygon, the lowest of two or three as near. That is 3 pieces, or 7: one
    by each polygon, one between each two and one in the middle.
  - Edge Bevel, the corner by itself, Round Level 1 or 2 (our Segments 2
    or 4): each patch piece copies the nearest polygon, a third each, and the
    strips go half and half.
  - Not named, so as before: Edge Chamfer's patches of 4 or more segments,
    Edge Bevel with other Segments (3, 5 or more), and the Mitering Styles
    that don't make the measured patch.
- **EBC-Q-MAT5 (not measured, keep as it is, 2026-12-28) Longer runs that
  meet at a corner of three** in Edge Bevel. Built only where each of the
  three is a single edge.
