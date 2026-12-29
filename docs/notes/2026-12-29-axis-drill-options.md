## What's new

- The **Axis Drill** step in a **Mesh Stack** has three new options: **Axis**
  can be **Auto** (it follows a flat outline's own direction, tilted or not),
  **Front Face Only** cuts just the side facing the outline, and **Select
  Sliced Edges** puts the new edges into a selection set.

## Build log

- Issue #2783, branch axis-drill-options, on top of split-drill: BTY-21..27 in
  `slicing/drill_front.rs`. Front Face Only cuts everything first, looks from
  the outline at the pieces it finds, and cuts again with only the front
  polygons; their neighbors get the points on the shared edges. Tests:
  `tests/axis_drill_step.rs`. Open: ADS-Q01..Q05. Not hand-checked.
