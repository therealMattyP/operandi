## What's new

- **Axis Drill** and **Solid Drill** can **Slice** with single polygons, walls
  and other drivers that aren't closed. For Axis Drill a polygon that stands
  edge-on is a line, cut through the whole mesh.

## Build log

- Issue #3114, rules EOC-01..24. `slicing/drill_open.rs` holds the polygons
  that cut but enclose nothing; `drill_split.rs` ties loose ends of a cut to
  the outline (EOC-08). Tests: `tests/drill_open_cutters.rs`,
  `tests/axis_drill_step.rs`. Open: `docs/questions/drill-open-cutters.md`.
  Not hand-checked.
