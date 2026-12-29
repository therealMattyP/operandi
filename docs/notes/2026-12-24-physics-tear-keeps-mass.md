## What's new

- Cloth that tears no longer flings bits of itself away. A point a tear
  cut loose, or a thin strip along the tear, used to fly off at hundreds
  of metres a second in slow motion; torn cloth now pulls back at the
  speed its own springs give it.

## Build log

- Torn cloth keeps its mass and parting overlaps adds no speed (Leo,
  2026-12-24, branch physics-tear-keeps-mass; found in the water balloon
  clip). `cloth_world.rs`: `ClothRun::cut` gives every point that isn't
  burnt at least the mass it had before the tear (`point_masses`, split
  out of `prepare`); burnt points still take their triangles' mass with
  them. `self_collide` (the point-to-point pass) gathers the part of a push
  that only undoes an overlap the pair already had at the substep's start
  in `still`, as the surface passes in `cloth_self.rs` already did, so the
  start positions move with it. Tests: `a_tear_keeps_every_points_mass`,
  `a_burnt_point_takes_its_triangles_mass_with_it` (cloth_world.rs),
  `layers_that_start_too_close_are_parted_without_being_thrown`
  (cloth_self_tests.rs; 3.7 m/s without the fix). Not hand-checked.
