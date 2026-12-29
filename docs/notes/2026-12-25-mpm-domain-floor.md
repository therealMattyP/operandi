## What's new

- Sand, snow, soil and slurry now rest on the floor of their domain box
  instead of about one grid cell above it, and stop at its walls.

## Build log

- `operandi-physics/src/mpm.rs`: the grid reaches one cell
  (`WALL_PAD_CELLS`) past each closed side, so the box faces are where
  points stop; `grid_corner()` is shared by the CPU (`mpm_world.rs`) and
  the graphics card path (`mpm_world_gpu.rs`). Tests:
  `material_rests_on_the_domain_floor`,
  `the_card_rests_material_on_the_domain_floor`. Not hand-checked in the
  app. A mesh floor still holds material about half a cell higher than the
  domain floor.
