## Build log

- `drill_mesh` and `drill_pieces` (`slicing/drill.rs`) are split into named
  steps before Axis Drill gets its missing options (issue #2783). No behavior
  change; both leave the function-size list.
