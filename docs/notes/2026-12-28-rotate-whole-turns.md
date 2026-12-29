## What's new

- **Rotate** keeps counting when you drag round its ring more than half a
  turn, in the 3D views and in UV views. It used to flip to the other side.
  An item keeps the whole number, so 450 degrees stays 450 between two keys.

## Build log

- Follows #2639; TRN-01..03, 05, 06 (measured). `swept_turn` in
  `viewport/handle_drag.rs` adds up each move the shorter way round. Rotate,
  Transform's rings and the Deform presets on Rotate use it in 3D; Rotate and
  Transform's ring in UV views (`uv_view.rs`), where the angle also jumped
  whenever the pointer crossed the left side of the centre.
- Our own choice, not measured: the same for Transform, the other Deform
  presets on Rotate, and UV Box Transform's rotation handle. Bend is
  unchanged.
- Left out: an item turned about another Action Center still folds whole
  turns away (`item_pivots.rs` `nearest_angles`). Whether TRN-03 covers that
  isn't clear from the measurement.
- Tests: `rotate_counts_whole_turns_round_the_ring_and_back`,
  `an_item_keeps_the_whole_turns_in_its_rotation`,
  `uv_rotate_counts_whole_turns`, `uv_box_transform_counts_whole_turns`. Not
  hand-checked.
