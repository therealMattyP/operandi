## What's new

- **Particles meet cloth and soft bodies.** A ball dropped on a sheet lies
  on it, rain runs off an awning, sticky particles cling to a flag. With
  **Push Bodies** on, particles push the cloth too: a hail of balls dents a
  trampoline, a heap weighs a hammock down.

## Build log

- Particles and cloth (PHYS-Q73, `docs/questions/particle-cloth.md`,
  branch physics-particle-cloth, on top of physics-particle-sticking).
  `operandi-physics/src/particle_cloth.rs` (stop, keep out, lean, cling,
  pushes through `push_by_grains`, resettle), wired in `particle_world.rs`
  and `stepper.rs`; `ClothWalls::nearest_hit` in `flip_cloth.rs`. Tests:
  `particle_cloth_tests.rs` (ball on a sheet, heap weighs a sheet down,
  sticky particle clings, ball pushes a soft box). Not hand-checked in the
  app.
