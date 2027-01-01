## Build log

- Cloth extensions: solvers that add to a cloth instead of being a world
  of their own (hair rods, volumetric soft bodies). A cloth lists them in
  `ClothDesc::extensions` by kind; one line per kind in
  `operandi-physics/src/cloth_extension.rs`. An extension may add points,
  lines and triangles before the run is built, give the masses, add edges
  (strain limit, tethers, self-contact), leave out the cloth's own stretch
  and bend springs, add an energy per point to the VBD sweeps (force,
  Hessian, energy, a step bound, optional Chebyshev acceleration), project
  after the constraints every substep (XPBD and VBD), and lose parts when
  points burn. Its per-frame scratch is made fresh each frame, so a
  resumed frame steps the same. A cloth with an extension steps on the CPU
  unless the extension says otherwise.
- Cloths without extensions step bit for bit as before (the full physics
  suite passes unchanged); tests use the `test_tug` kind
  (`test_worlds.rs`) in `cloth_extension_tests.rs`.
- Not built yet: a call before the rod projections and access to the
  rods' turns for hair styling (comes with the hair port), core and app
  settings for extensions (each kind adds them with its item).
