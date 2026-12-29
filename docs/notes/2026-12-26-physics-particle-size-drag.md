## What's new

- **Particles** have a **Drag by Size** switch under **Drag**. On, small
  particles are slowed more by the air than big ones, as fine drops are,
  so a spray with **Size Random** fans out and drifts instead of falling
  as one block. Off (the default, and in every existing scene) nothing
  changes.

## Build log

- Drag by Size: Drag is the rate at size 1 and a particle of size `s` is
  slowed at Drag / s² (Stokes drag on a drop, with mass growing as s³).
  `operandi-physics` `particle_world.rs` `drag_rate`, field
  `ParticleSystemDesc::drag_by_size`; core `ParticleSystem::drag_by_size`,
  command `operandi.physics.particles.set attr:dragBySize`, channel
  `particlesDragBySize`, scene feature `particle_drag_by_size`. A system
  with it on steps on the CPU (the graphics card's kernel has one drag
  for all). Tests: `particle_drag_tests.rs` (off: sizes 0.5 and 2 slow
  alike; on: 4 × and 1/4 × Drag), core `physics_particle_drag.rs`
  (command, query, channel, undo, save and reopen). Not hand-checked in
  the app.
