# Cloth rest length and cloth that holds liquid (the water balloon)

- **PHYS-Q65 (open).** Cloth rest length as a value, beyond the handoff
  spec (asked for by Leo, 2026-12-22, as part of rebuilding the water
  balloon clip, where stretched rubber snaps away from the water): a cloth
  point's **restScale** (default 1) scales the rest length of the stretch
  and bend springs on it (a spring takes the mean of its two points), its
  tether lengths (the mean of the point and its pin) and its kept-shape
  offset, held to 0.05 to 20; not a number reads as 1
  (`operandi-physics/src/cloth_drive.rs`, `cloth_world.rs`
  `ClothRun::rest_scaled`). Tearing (`breakStretch`) and the strain limit
  measure against the scaled length, so a cloth pre-stretched by restScale
  0.5 tears at breakStretch below 1. The start volume a closed cloth's
  Pressure keeps does not change, and masses stay. Read at the start of
  each frame like the other cloth values; a cloth with it steps on the CPU.
  The cloth tab's Add Value lists it, starting at 1. The name, range and
  the choices above are Operandi's own; no reference behaviour is
  measured. Not covered: rest scale per spring direction (warp and weft),
  on bonds between particles, and on soft bodies.
- **PHYS-Q63 (open).** Liquid a closed cloth holds, beyond the handoff spec
  (asked for by Leo, 2026-12-22, as part of rebuilding the water balloon
  clip): a cloth whose triangles make a closed surface (every edge shared
  by two triangles that go round it opposite ways), that has neither a
  torn spring nor a burnt point, with Push Bodies and Collide on, holds the
  liquid of a liquid with Push Bodies that it encloses: the voxels whose
  centres a vertical ray through each column of voxels finds inside
  (even-odd crossings of the cloth's triangles), each counted by its
  particles' share of a full voxel, read once a frame after the liquid
  stepped (`operandi-physics/src/cloth_hold.rs`). Less than 2 % of the
  cloth's volume isn't held. For that frame the cloth's free points carry
  the liquid's mass, shared by their part of the cloth's area, and after
  each substep's springs the cloth's volume is projected up to the held
  volume when it is below (one-sided, no compliance). The liquid's weight
  therefore pulls on whatever holds the cloth up. A torn or burnt cloth is
  open: it holds nothing, drops its Pressure (`ClothRun::cut`), and the
  liquid no longer meets triangles on a torn spring or a burnt point
  (`flip_cloth.rs`), so it runs out through the gap. Its points are marked
  `holding` while it holds; once it tore, each holding point is moved back
  out of the liquid every substep as far as it went in over that substep
  (`cloth_hold::keep_out`, `LiquidField::way_out`), so the rubber slides
  off the water instead of squeezing it out of the hole, and a point out of
  the liquid holds nothing any more. While they peel off, the holding
  points' triangles are no wall for the liquid (`cloth_hold::peeling`):
  rubber is about a hundredth of the water's mass, and as a wall moving at
  the rubber's snapping speed it threw a popped balloon's water into spray.
  A cloth wall pushes the liquid only with its motion across itself. Every number and choice here is
  Operandi's own; no reference behaviour is measured. Not covered: the
  weight pressed hardest at the bottom (it is spread by area), air in a
  half-full cloth pushing back, a cloth that holds two liquids (the one
  with more inside counts), ropes.
