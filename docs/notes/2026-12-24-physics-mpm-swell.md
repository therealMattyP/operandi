## What's new

- A Material Body's points read a new simulation value, **swell**: how
  many times its size as made each point grows to (0.2 to 5, 1 by
  default), eased in over a frame. The body keeps its mass. Sand, snow
  and soil push apart when they swell and don't pull together below 1;
  liquids leave it aside. Rules can read how far a point has swollen as
  **swollen**, and a swollen point shows that much bigger, so a Particle
  Surface wraps a swollen body whole.

## Build log

- Swelling material points (PHYS-Q64, `docs/questions/material-swell.md`;
  Leo, 2026-12-24, branch physics-mpm-swell, for the popcorn scene).
  `mpm_swell.rs` keeps each point's deformation against its size as made:
  the law sees it against the swollen size and its stress acts over the
  swollen volume. A new `swell` eases in over the frame's substeps from
  the `swollen` the last frame reached; applied at once, an elastic block
  told to be 0.7 of its size collapsed to a point. While a body shrinks
  it gets more substeps for the stretch it is under. Both solvers
  (MLS-MPM and position-based) read it, and bodies sharing one grid ease
  in too. A body swollen far steps on cells grown with its most swollen
  points, so they stay within three quarters of a cell: on its grid as
  made, a mesh-filled block swollen 3 times flew apart to more than 4.6
  times as wide, and so did the popcorn's foam. Core lists `swell` in
  `KNOWN`, starting at 1, and refuses `swollen`. Shown points'
  sizes are multiplied by `swollen` (`physics_point_values.rs`): with
  blobs sized as made, the popcorn's swollen foam showed as layers of
  small blobs with creases between them. The physics crate's elastic material grows
  and shrinks cleanly but isn't offered in the app yet. Tests:
  `mpm_swell_tests.rs`, `physics_sim_values.rs`. GUI QA item 71, not
  hand-checked.
