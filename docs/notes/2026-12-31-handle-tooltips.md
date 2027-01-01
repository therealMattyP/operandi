## What's new

- **Tool handles** in the 3D view show their tooltip right beside the handle,
  on the side away from the mesh. It used to land on the toolbar above the
  view or below it.

## Build log

- Every 3D handle tooltip was placed around the whole view, since the handles
  aren't widgets of their own. One shared placement now
  (`viewport/handle_tip_place.rs`, UIC-05): above or below the pointer, away
  from the middle of what the tool works on, turned or slid to stay in the
  view, and wrapped at 260 points.
- Near the centre square two tooltips could show at once: the handle's and
  the move cross's. Only the one a press takes shows now (UIC-328).
- Tests: `handle_tip_place_tests.rs`.
