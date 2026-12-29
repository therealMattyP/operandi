# Particles that stick to each other

- **PHYS-Q72 (open).** Particles that stick to each other, beyond the
  handoff spec (asked for by Leo, 2026-12-25, for foam that stacks into a
  head, as one of the general building blocks for his test scenes): a
  particle's **cohesion** value, in pascals like sand's (PHYS-Q44), works
  in a Particles item with Keep Apart. Each substep, before Keep Apart,
  every pair of free particles of the same system closer than 1.25 times
  the sum of their radii is pulled together with `c · π r²` newtons
  (`c` the mean of the pair's cohesion, `r` the smaller radius); the
  pair ends the substep closing no faster than brings it to touching (0
  once it touches), so faster closing is taken out like a sticky contact
  that doesn't bounce. With that pull as the load, the system's Friction
  holds the pair against sliding (Coulomb). A particle takes the mean of
  its pairs' pulls (like Keep Apart's pushes, so a crowd of light foam
  bubbles doesn't squash itself into lumps) and the sum of their holds.
  The velocity change also moves the particle in that substep. Asleep
  and stuck particles hold others but don't move. Every pair reads the
  particles as they came in, so runs repeat bit for bit
  (`operandi-physics/src/particle_cohesion.rs`).
  Without Keep Apart, or without any particle above 0, nothing changes
  between particles.
  **Bodies** (2026-12-25, same request): with Collide, after the
  collisions of each substep a free sticky particle closer to a body's
  surface than 1.25 times its radius is pulled onto it with
  `c · π r²` (its own cohesion and radius) and held against sliding
  relative to the surface with the system's Friction, the same way as
  between particles; the body isn't pushed back. This doesn't need Keep
  Apart. `stick` keeps working as before.
  **Two Particles items** (same request): once a frame, after every item
  has stepped, pairs of particles of two different items that both have
  Keep Apart, where one of the pair has cohesion above 0, are kept apart
  to their radii (4 passes, mean of the pushes, 0.2 of the move kept as
  velocity) and stick as above, with the frame's length as the step.
  Dry pairs of two items still pass through each other, as before.
  **Breaking under load** (same request): the solver writes
  `cohesionLoad` on the particles of an item with a sticky particle: the
  most any pair or body asked of the particle's hold in the frame
  (parting or sliding impulse over what the cohesion and Friction give),
  so above 1 it slipped. It is cleared at the start of each frame. A rule
  that sets cohesion to 0 when it is high breaks the particle off for
  good; there is no built-in break.
  The reach (0.25), the mean of the pair, the unit, once-a-frame between
  items and the load's measure are Operandi's own; no reference
  behaviour is measured. Not covered: particles and cloth (they don't
  meet at all yet), bodies pushed back by the pull, pairs between two
  items within a frame's substeps, a built-in break strength,
  cohesion on the graphics card (Keep Apart already keeps a system on
  the processor; body sticking with Collide alone does too, since a
  system with values steps on the processor).
