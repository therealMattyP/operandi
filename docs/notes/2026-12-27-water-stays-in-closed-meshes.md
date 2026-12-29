## What's new

- Water no longer leaks through the walls of a cup or bucket, whether it stands still or tips over.

## Build log

- Two causes of liquid getting out of closed meshes with walls thinner than
  about a voxel. Even Particles put water in voxels behind a thin wall
  (`flip_reseed.rs` `spot`, `Outlets`; `flip_sheet.rs` `bridges`): they now
  check `flip_thin.rs` `parted`. The Rapier solver gave an animated body its
  centre of mass's speed where everything that meets it expects its
  origin's (`rapier_solver.rs` `tracked_velocity`), so hits on whitewater,
  smoke, particles and cloth from such a body change too. Tests:
  `a_still_cup_thinner_than_a_voxel_holds_water`,
  `a_tipping_cup_thinner_than_a_voxel_holds_water`. Narrow Band's own
  seeding (`flip_band.rs`, off by default) isn't checked.
