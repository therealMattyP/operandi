## What's new

- **Loop Slice** now leaves everything it made selected: press **2** for Edge
  mode and the new loops are selected, **3** for Polygon mode and both halves of
  every cut polygon are. What you had selected before stays selected.
- **Polygon Slice** keeps both halves of each selected polygon selected. Before,
  one half dropped out.

## Build log

- Jason's report (2026-12-31): polygons, Loop Slice, drop, Edge mode showed no
  edges. The tool only filled the list of the mode it ran in; neither Drop nor
  the mode switch lost anything, and it was never right since the public
  history starts (2026-11-23). `slicing/loop_slice_select.rs` follows SAS-01..12,
  Polygon Slice SAS-20, 21 (`slice.rs` `preview`). Loop Slice's Split also
  renumbered polygons without the selection following; fixed. Split's caps are
  no longer selected (SAS-10). Our choice: Split selects both sides of a gap
  (SAS-08). Tests: `loop_slice_selection.rs`, `slice_tools.rs`. Not
  hand-checked. Open: docs/questions/loop-slice-selection.md.
