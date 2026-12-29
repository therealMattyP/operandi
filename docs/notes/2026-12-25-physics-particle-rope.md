## What's new

- **Cloth is a collider like any other for particles.** Particles bounce
  off cloth with Bounce, keep the cloth's Thickness off its surface, die
  on it with Die on Hit, ride it with Stick, and rules read `@hit` on cloth.
- **Particles meet ropes.** A ball rests on a taut rope and, with Push
  Bodies on, weighs it down.

## Build log

- Particles and ropes, bounce, Thickness, Die on Hit, Stick and `@hit` on
  cloth (PHYS-Q73, `docs/questions/particle-cloth.md`, branch
  physics-particle-rope, on top of physics-particle-cloth and the rope
  contacts branch). `operandi-physics/src/particle_rope.rs` (segments from
  `cloth_strands.rs`, pushes through `push_by_grains`),
  `particle_cloth.rs`, `hits.rs` (`@hit` on cloth). Tests in
  `particle_cloth_tests.rs` (bounce, thickness, die on hit, stick rides a
  sheet, `@hit` rule, ball on a rope). Hand check in the app: see the PR.
