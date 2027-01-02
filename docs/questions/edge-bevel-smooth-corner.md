# Edge Bevel: smooth corners

- **EBK-Q01 (answered 2026-12-29, EBK-15).** One unselected edge that splits
  a flat side at a corner of three or more rounded Edge Bevel strips: the
  corner is the plain one and that edge ends at its corner point. Built for
  Default and Patch (`Strips::unsplit_corner`); the maintainer agreed that
  points on the rim move. Where only two strips meet, the point stays on the
  edge (EB-CB-02).
- **EBK-Q04 (open).** The same corner where two or more unselected edges
  split the same side, or where the surface bends at the unselected edge.
  Not measured; each point still slides the Inset along its own edge.
- **EBK-Q05 (answered 2026-12-29, EBF-01..03).** An unselected edge leaving a
  corner that doesn't bend outward all round (a sunk or raised outline). The
  measured point slides the Inset along that edge (EBF-02), and at shallow
  angles that folds a strip over itself (EBF-03). Deliberate difference,
  agreed with the maintainer: where it would fold, the corner is the one a
  whole side has, the round of EBF-01 where three strips meet and one point
  where two do. The unselected edge ends at the round's point nearest to its
  own direction, which can't be measured. Everywhere else the point slides as
  measured, also exactly in line with an outline edge, where one strip has no
  width at the corner but doesn't fold (EBF-05).
- **EBK-Q02 (open).** Corners where some strips bend out and others in. The
  rule is measured (EBK-14, EBK-17), but Default fills that corner with its
  own even grid on purpose. Left as it was in every style.
- **EBK-Q03 (open).** Four strips in Edge Bevel's Default style also use the
  even grid, so only Edge Chamfer and the Patch style got the smooth surface
  there. Default keeps the grid until the maintainer wants it changed.
- **EBK-Q06 (open).** A picked **Profile** on a corner of three or more
  strips that isn't square. Plain rounds turn about the point the Inset along
  each strip's own edge (EBK-19); with a profile it isn't measured, so those
  corners are drawn as before, about the old corner (2027-01-02).
- **EBK-Q07 (open).** Corners of three or more strips where a side isn't flat
  (a cube with one corner pulled out). The measured side points follow the sum
  of the two edges' directions; Operandi lays them into the polygon's average
  plane, up to about 0.2 x Inset away. Also open: mixed corners beside a
  leaning wall, about 0.3 x Inset (EBK-17). Left as they were (2027-01-02).
