# Edge Bevel: smooth corners

- **EBK-Q01 (open).** An unselected edge that also runs into a corner of three
  rounded Edge Bevel strips. The measured corner is the plain one and that
  edge ends at its corner point (EBK-15). Ours cuts the patch's corner off
  there instead, which moves points on the rim, so it needs the maintainer's
  yes. Until then that corner stays as it was. Edge Chamfer already matches.
- **EBK-Q02 (open).** Corners where some strips bend out and others in. The
  rule is measured (EBK-14, EBK-17), but Default fills that corner with its
  own even grid on purpose. Left as it was in every style.
- **EBK-Q03 (open).** Four strips in Edge Bevel's Default style also use the
  even grid, so only Edge Chamfer and the Patch style got the smooth surface
  there. Default keeps the grid until the maintainer wants it changed.
