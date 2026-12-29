## What's new

- Smoothed meshes play faster when a morph, rig or cloth moves the whole
  mesh: about 5 times faster with `Tab`, about a quarter less time per
  frame with `Shift+Tab`.

## Build log

- A small smooth mesh most of whose points moved draws as patches on the
  graphics card from then on, until its polygons change
  (`subdivision_view.rs` `moves`, branch smooth-mesh-playback-speed); its
  stored surface was worked out and sent again whole every frame. Meshes
  with creases, locked polygons or a procedural layer stay stored: their
  patches look different. The wire of such patches never fades
  (`PatchNet::steady_wire`), as a stored surface's never does.
  `PatchState::update` places everything again on every core when most
  points moved. Tests: `moving_patches_tests.rs` (the picture test needs a
  graphics device, so cloud CI skips it),
  `moving_every_point_matches_a_full_build`; timing: `morph_frames`.
  M1 Max, 17,424 points, one moved frame: Tab 135 -> 25 ms, Shift+Tab
  102 -> 74 (its net is still worked out whole, on one core). Not
  hand-checked.
