## What's new

- **Sticky particles cling to bodies.** A particle with a **cohesion** value
  now sticks to the bodies it touches instead of bouncing off, and hangs
  under a ledge while its cohesion beats its weight.
- **Two Particles items stick to each other.** Where both keep apart and one
  of a pair is sticky, their particles push apart and stick.
- **Clumps can break apart.** A rule can read `@cohesionLoad`, how hard a
  particle is pulled against its hold, and take its cohesion away so it
  breaks off for good.

## Build log

- Cohesion to bodies, between two items, and `cohesionLoad` (PHYS-Q72,
  `docs/questions/particle-cohesion.md`, branch physics-particle-sticking,
  on top of physics-particle-cohesion). `particle_cohesion.rs`
  (`cohere_bodies`, `between`, `start_frame`), called from
  `particle_world.rs` (`stick_to_bodies` after the collisions, `between`
  after every item stepped). Tests in `particle_cohesion_tests.rs`. Not
  hand-checked in the app.
- A hold closes the gap to touching as a move only and keeps just the
  stop of the parting speed, so a hanging particle no longer overshoots
  into its holder and swings between gap and overlap (which, once Keep
  Apart stopped turning its moves into speed, doubled `cohesionLoad`).
  Keep Apart now runs before the pull. Found in a combined test of the
  open particle PRs.
