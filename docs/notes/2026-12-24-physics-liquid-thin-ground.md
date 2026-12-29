## What's new

- Liquid lies on a one-polygon ground, a thin plate or in an open bowl
  instead of falling through, whichever way the polygons face. The body
  can be a Collider or Kinematic; a thin Dynamic body still doesn't hold
  liquid.

## Build log

- Liquid and bodies without an inside (found while testing, 2026-12-24, branch
  physics-liquid-thin-ground). No voxel centre lies in a triangle mesh or a
  plate thinner than a voxel, so the FLIP grid never saw it.
  `flip_thin.rs`: the dry side of such a body counts as solid for two
  voxels (which side is wet comes from the liquid near each place), faces
  the body goes through are shut where both sides are wet, and a particle's
  hop ends on the surface (`stay_on_side`). Scenes without such bodies run
  as before. About 7 % more time a frame on 587,000 particles
  (`thin_speed_probe`). Tests: `flip_thin_tests.rs`,
  `water_lies_on_a_flat_ground`. Not hand-checked: PHYSICS_GUI_QA item 63.
  Not covered: thin Dynamic bodies, and the graphics card's path is
  untested (this machine has none).
- Seen on the way, not changed: a shallow pool on a thick block whose top
  is about 0.3 voxels into a voxel packs down to a fifth of its depth
  within 60 frames with Even Particles off.
