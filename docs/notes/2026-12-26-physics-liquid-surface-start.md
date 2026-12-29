## What's new

- A **Particle Surface** is already full on the solver's start frame (and
  the frames before it), in the shape the liquid, sand or particles start
  with, so a shot can begin there without the surface popping in (#2517).

## Build log

- #2517. `ParticlePoints` keeps the start frame's particles apart
  (`held`) while a solver hasn't started; only a Particle Surface (and its
  Freeze and value list) reads them, so the source item still shows its own
  mesh there. `physics_runtime.rs` `particles_at`, `frame_to_read`;
  `physics_surface.rs` `surface_points`. Held points are only read while the
  scene has a Particle Surface. Tests:
  `a_liquid_surface_is_full_on_the_start_frame`,
  `freeze_on_the_start_frame_keeps_the_start_shape`. Before anything is
  simulated the surface is still empty. Not hand-checked in the app.
