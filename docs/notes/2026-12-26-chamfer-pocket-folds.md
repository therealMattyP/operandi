## What's new

- **Edge Chamfer** no longer folds over itself at the corners of a pocket cut
  with a Boolean; the chamfer keeps its width all the way around the corner.

## Build log

- Edge Chamfer's corner point goes where the two strips' sides cross when an
  unselected edge splits a flat surface there (#2227, branch
  chamfer-pocket-folds). `edge_bevel_junctions.rs` `Strips::flat_mitre`.
  Tests: `edge_chamfer_pocket.rs`. Not measured: EBC-Q-SPL1. Still open:
  a chamfer ending on a floor with an inner ring (EBC-Q-SPL3). Not
  hand-checked.
