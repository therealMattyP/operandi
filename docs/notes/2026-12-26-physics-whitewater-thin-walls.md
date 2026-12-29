## What's new

- Spray, foam and bubbles stay inside a glass or any other thin-walled
  container made of a mesh, as the liquid does. Before, they went straight
  through its wall and fell away or lay outside it.
- Particles with Keep Apart no longer squeeze through a thin wall when
  their neighbours crowd them against it.
- Sticky particles (a cohesion value) no longer get pulled through a
  thin wall by their hold on it.

## Build log

- Whitewater asked only whether a particle's new place is inside a body
  (`Solid::holds`); a mesh with no inside holds no point. Now each step's
  way is also cast against the colliders (`Solid::crossing`,
  `WhitewaterWorld::crosses`): spray lands on the wall, foam and bubbles
  slide along it. New particles are made only on the liquid's own side of
  a wall that goes through their voxel (`LiquidField::centre`).
- Test: `a_thin_walled_glass_holds_its_whitewater` (3,123 particles
  outside the glass after 6 frames without the change, none with it).
- Particles: the wall is now cast against from where each particle
  really started the substep (Keep Apart and cohesion move it too), for
  short moves as well, and a move that still passes a wall after the
  pushes out goes back (`particle_world.rs` `first_touch`,
  `passes_a_wall`). Test: `a_thin_walled_glass_holds_a_crowd_of_particles`
  (2,598 of 8,000 out of the glass without the change, none with it).
  Sticky particles: after the hold on a body, a particle whose way from
  its start now passes a wall goes back too (`keep_off_walls`). Test:
  `a_thin_walled_glass_holds_a_crowd_of_sticky_particles` (6,432 of
  8,000 out of a closed thin can without it, none with it).
  The graphics card's particle step needs no change: a system steps
  there only without Keep Apart, values or a mesh collider
  (`particle_world.rs` `on_gpu`), so it never meets a thin wall.
- Showcase probe "beer": its head bubbles emit from the foam; 41,000 of
  its 60,000 were outside the glass and falling, so the budget ran out.
