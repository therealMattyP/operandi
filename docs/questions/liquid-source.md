# Liquid source: Keep Full

- **PHYS-Q61 (open).** A liquid source, beyond the handoff spec (asked for
  by Leo, 2026-12-23, plan section 15, for the syrup clip's pouring thread,
  a tap, a nozzle or a hose): a Liquid Material Body's **Keep Full**
  (`ContinuumSettings::keep_full`, `attr:keepFull`, channel
  `continuumKeepFull`) with **Keep Full Start** and **Keep Full End**
  (`keep_full_start`, `keep_full_end`, a frame or Auto) makes its mesh a
  source (`operandi_physics::FlipSource`, `flip_source.rs`). Every step into
  a frame from Start to End, each voxel the shape covers, swept back against
  the source's velocity v over the step of h seconds (the shape tested at
  points v·h·s/n for s = 0..n, n = ⌈|v·h| / (0.5 Δx)⌉), is topped up to the
  particles a full voxel holds there (its stratified sub-voxel centres
  inside the shape), new particles drawn at random with a key of the seed,
  the source, the frame and the step's end; the particles inside take the
  source's velocity. After the pressure solve, a moving source (v ≠ 0) sets
  every face of the voxels whose centre is inside it to v, so gravity and
  pressure can't drag more through it: a nozzle of area A pours A·|v|
  (measured within 5 % with gravity on). A still source holds nothing, so
  liquid can flow out of it under gravity. Auto Start also fills the mesh at
  the start; a Start frame leaves it empty until then. An End before the
  Start never fills. A source doesn't seed inside bodies. It needs its own
  scene file version (`scene-features/keep_full.feature`). Names and the
  sweep are Operandi's own; no reference behaviour is measured. Not
  covered: a source that moves with its animated mesh (it stays where the
  mesh is at the start), a rate in litres a second, a source that removes
  liquid (a drain).
