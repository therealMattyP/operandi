## What's new

- **Boolean** with **Last Selected** works between meshes: the one you picked
  last cuts each of the others.
- **Boolean** changes only the pieces with selected polygons, when you're in
  **Polygons** mode and some are selected. Before, that selection was ignored.

## Build log

- What is picked decides what a Boolean changes (issue #2783, branch
  boolean-pick-order): BTY-13/15 and BTY-16, over several meshes BTY-40..47.
  `slicing/boolean_targets.rs` gathers one job per changed mesh; pieces that
  take no part go round the engines (`Gathered::aside`) and keep their
  polygons and kinds. All changed meshes are one undo step, or none changes.
  Tests: `tests/boolean_types.rs`. Open: BTY-Q04, BTY-Q05. Not hand-checked.
