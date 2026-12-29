# Liquid that takes other elements in

- **PHYS-Q51 (open).** Liquid that takes other elements in, beyond the
  handoff spec (asked for by Leo, 2026-12-22, plan section 10, for a water
  balloon that bursts and ice or snow that melts): a liquid (FLIP Material
  Body) gets **Fill Mesh** (`fill_mesh`, default on; off starts it empty,
  the mesh only setting the domain), **Take In From** (`take_from`: a
  Particles item, a cloth or a Material Body that isn't liquid) and **Take
  In by Value** (`take_by`); `FlipDesc::takes` (`FlipTake { from, value }`).
  At the start of each frame the stepper reads the elements of Take In From
  as the frame before left them. Each particle or material point whose
  value is above 0 becomes one liquid particle at its place with its
  velocity. A closed cloth (its untorn triangles, without removed points,
  close up; no torn springs) with the value above 0 on any point fills its
  inside with liquid, seeded as a mesh fill is (Resolution's particles per
  voxel, jittered by the frame) in the voxels that hold no liquid yet (no
  particle and no narrow-band cell), moving at the cloth's mean velocity.
  The elements stay: a rule that sets `remove` takes them away, and a cloth
  that keeps the value fills again only where liquid left. It needs its own
  scene file version (`scene-features/liquid_take.feature`). Code in
  `operandi-physics/src/flip_take.rs`. Every name and the timing are
  Operandi's own; no reference behaviour is measured. Not covered: liquid
  that pushes the cloth around it or is held by it (no two-way coupling
  yet), taking in bodies or smoke, a share of the value (a point is wholly
  liquid or not), keeping the element's values on the new liquid.
