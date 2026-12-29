## What's new

- The **Boolean** command keeps a subdivided mesh subdivided. It used to turn
  the whole result into plain polygons; now the cut walls join in and stay
  flat, as in the Mesh Stack step.

## Build log

- Issue #2783, branch boolean-smoothed-command: BTY-83. `command_kinds` in
  `slicing/boolean_smoothing.rs` picks the step's rule for a smoothed target
  and leaves a plain target plain. BTY-80..82 needed no code. Not
  hand-checked.
