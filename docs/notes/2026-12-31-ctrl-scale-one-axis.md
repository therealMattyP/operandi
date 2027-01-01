## What's new

- **Scale**, dragged in empty space, no longer always scales all three axes: sideways
  scales one axis and up or down another. Hold **Ctrl** before you press to scale only
  the axis you drag along first. The centre handle still scales everything evenly.

## Build log

- Scale's empty-space drag follows the measured rules CSC-01..12
  (`viewport/scale_haul.rs`, branch ctrl-scale-one-axis); it was uniform (HM-32, a
  guess). The axes are the Action Center's. Tests: `csc*` in `ctrl_constrain_tests.rs`.
- Not measured, so left as it was or our own choice: docs/questions/scale-empty-space-drag.md.
  Not hand-checked.
