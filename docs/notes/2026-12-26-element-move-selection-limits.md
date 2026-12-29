## What's new

- **Element Move** now keeps to your selection: with something selected, only
  the selected points move. Select nothing to drag anything, as before.

## Build log

- Selection limits (EMV-40, branch element-move-selection-limits, on top of
  element-move-always-raycast): `tweak.rs` `limit_to_selection`. Topology Pen,
  Drag Snap and Drag Snap Rigid still ignore the selection. Tests: `emv40_*`
  in `deformers/tweak_tests.rs`. Open: `docs/questions/element-move.md`. Not
  hand-checked.
