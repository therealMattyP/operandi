## What's new

- The arrow keys walk loops again when the mesh also has a curve in it: **Next Loop**,
  **Previous Loop** and their **Add** versions, and **Ring**, **Select Less** and
  **Shrink** too. The curve must not be connected to the piece you're walking on.

## Build log

- These commands refused as soon as the mesh had any polyline, wherever it was
  (found by Greg). They now follow the rule **Loop**, **More**, **Grow** and
  **Connected** already had: only picks on or connected to a curve are refused
  (`selections/selection.rs` `selection_supported_with_polylines`). Tests in
  `loop_ngon_rim.rs` run each command with and without the curve and compare.
- Still refused with a curve anywhere in the mesh: Close Loop, Select Between, the
  Convert buttons, Boundary and Invert Connected. Not checked by hand.
