## What's new

- **Center Pinch** pulls in the points that started under the brush, and no
  longer sweeps others along. A click without moving does nothing.

- **Spin** turns by how long you keep moving, not by how many times the mouse
  reports. A click without moving does nothing.

## Build log

- SPN-06, SPN-07 (branch sculpt-spin-center-pinch, on top of
  sculpt-clay-build-up). One pointer move takes a point 0.4 x Offset Amount x
  the tip weight now x the tip weight at its place at the press of the way to the
  spot (`sculpt.rs` `center_pinch_moves`). Tangent Pinch is unchanged. Tests:
  `tests/sculpt_center_pinch.rs`, the spec's numbers within 2 %. Open:
  `docs/questions/sculpt-spin-center-pinch.md`. Not hand-checked.
- SPN-01..05: Spin turns 5 rad/s x Offset Amount x tip weight, a move counting
  for 0.1 s at most and the first for 0.034 s (`Stroke::pointer_move`). Each
  move's time comes from `input_devices/pointer_sample.rs`: AppKit's on macOS;
  on Windows and Linux, when it reached the window, which the vendored
  egui-winit now records. Tests: `tests/sculpt_spin_time.rs`,
  `moves_in_one_frame_keep_their_own_times`. Not hand-checked.
