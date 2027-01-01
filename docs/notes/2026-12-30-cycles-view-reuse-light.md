## What's new

- **Cycles** in the viewport stays sharp while you orbit, pan and zoom. It keeps the light it already worked out instead of starting over from coarse blocks each time.

## Build log

- `graphics/reuse_light.rs` + `.wgsl`: the last clean picture is redrawn from the new camera with each
  pixel's distance, corrected by a running average of the coarse moving pictures, and faded out as the
  still picture gains samples. A finished picture is Cycles' own. Our own code; the idea is common
  (temporal reprojection), nothing was taken from Tambora.
- Only camera moves reuse light: any other change gets a new `light_epoch` (`render/cycles_view.rs`).
- Cycles hands over its Depth pass through its own output driver, so Cycles itself is unpatched. The C
  interface changed: ABI 56, rerun `scripts/build-cycles.sh`. Final renders don't use any of this.
- Tests: `graphics/reuse_light_tests.rs` (no ghosts, finished picture untouched, edits forget old
  light), `cycles_view_reuses_light_across_camera_moves_only`, `cycles_view_hands_over_light_with_its_distances`,
  `live_pictures_know_their_distances_and_samples`. Timing: `cycles_view_time_to_a_clean_picture`
  (`BENCH_REUSE=0` is the view as it was).
- Known limits: mirrors and glass show a soft reflection while moving; surfaces that come into sight
  are soft until the camera stops. The Preview window doesn't use it yet. Not hand-checked.
