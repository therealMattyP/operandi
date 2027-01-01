## Build log

- `cut_polygon` (`slicing/drill.rs`) is split into named steps, and
  everything that splits one polygon now lives in `slicing/drill_split.rs`,
  before the drills learn to cut with open cutters (issue #3114). No behavior
  change; it leaves the function-size list.
