# Particles meet cloth

- **PHYS-Q73 (open).** Particles and cloth (and soft bodies, which are
  closed cloth), beyond the handoff spec (asked for by Leo, 2026-12-25,
  as a general building block: until now they didn't meet at all). A
  Particles item with Collide meets every cloth with Collide where the
  frame before left it, held still (`flip_cloth.rs`'s walls bucketed by
  the largest particle diameter), as sand does (`mpm_cloth.rs`). After
  each substep's body collisions a free particle whose move went through
  a triangle stops on its own side (with the system's Friction along
  it), one closer to a triangle than its radius goes out to it, and one
  within 1.05 radii moving into it leans on it; there is no bounce. A
  particle with `cohesion` within 1.25 radii is pulled onto the cloth and
  held against sliding like on a body (PHYS-Q72). With the Particles
  item's Push Bodies on, each change of momentum goes to the triangle's
  points by their weights and the cloth takes it in the same frame
  through the sand's path (`cloth_grains.rs`, laden as with sand), when
  the cloth's own Push Bodies is on. After the cloth has stepped, a
  particle that ended the frame on the other side of the cloth from
  where it started goes back to its side (`ClothWalls::resettle`). A
  stop faster than 0.5 m/s counts as a hit for event emitters. Such a
  system steps on the processor (`particle_cloth.rs`). All of this is
  Operandi's own design; no reference behaviour is measured. Since the
  first version: particles bounce off cloth and ropes (Bounce, above
  0.1 m/s), keep the cloth's Thickness plus their radius off the
  mid-surface, die on cloth with Die on Hit, ride it with Stick (stuck
  to a triangle by its weights) and read `@hit` on cloth. Ropes are met
  as segments (`cloth_strands.rs`), pushed through the same path. Not
  covered: the cloth moving within the frame (fast cloth can let a
  particle through, as with liquid), particles meeting cloth on the
  graphics card, sticking to ropes. A particle exactly over a triangle corner
  can miss the cloth's nearest point for a substep (the same edge
  tolerance as liquid and sand).
