## What's new

- A liquid can **Start Asleep**: it stands in its starting shape, even in
  the air, until a moving body touches it, then all of it flows (#2519).

## Build log

- #2519. A liquid whose particles all have `sleep` above 0.5 isn't stepped;
  `FlipWorld::wake_touched` wakes it (all `sleep` to 0) when a body moving
  faster than 1 cm/s comes within a voxel of a particle, or when a rule woke
  some particles. `flip_sleep.rs`. Start Asleep in the Material Body panel
  and `continuum.set attr:asleep` set the `sleep` value, so no new saved
  data. Tests: `flip_sleep_tests.rs`, `physics_liquid_asleep.rs`. Cloth,
  particles and other materials don't wake it yet. Not hand-checked in the
  app.
