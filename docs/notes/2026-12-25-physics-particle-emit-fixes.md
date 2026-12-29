## What's new

- **Keep Apart** no longer throws particles born on one spot metres
  apart, and **Roll** has rolling resistance: rolling particles come to
  rest. A pour from a point emitter stays a small patch.

## Build log

- Burst on the automatic start: the fix is #2457's (on main); this branch
  keeps its test `physics_emitter_burst.rs`, which also checks a later
  Start.
- Keep Apart moves no longer become speed (`APART_SPEED` is gone): two
  overlapping particles lose only their closing speed. Roll slows by
  `ROLL_RESIST` (0.2 of the friction impulse) per contact, on the processor
  and the graphics card (`particle_gpu.wgsl`).
  `particle_world.rs`. Tests: `a_pour_on_one_spot_stays_a_small_patch`
  (0.68 m, was 3.9 m), `a_rolling_particle_spins_on_the_ground` now
  checks the slowing; `sticky_particles_ride_the_moving_body_where_they_landed`
  no longer expects loose particles to lag (at rest they ride along).
