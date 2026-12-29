## What's new

- **Particles stick to each other.** Give particles with **Keep Apart** a
  **cohesion** value (in pascals, like sand's) and they pull together and
  hold on to the particles they touch: foam stacks into a head, wet crumbs
  clump, a pour heaps up instead of spreading over the ground.

## Build log

- Cohesion between particles (PHYS-Q72, `docs/questions/particle-cohesion.md`,
  branch physics-particle-cohesion). `operandi-physics/src/particle_cohesion.rs`,
  called before `keep_apart` in `particle_world.rs`. Tests:
  `particle_cohesion_tests.rs` (pull within reach, none beyond, hanging at
  the weight threshold, sticky pour heaps up, a crowd of sticky foam
  bubbles keeps its spacing). Not hand-checked in the app.
