## What's new

- **Shallow Water** (Animate > Dynamics > Water): rivers, floods, puddles
  and pools over any collider, with bodies that float, sink and make
  waves. The water surface carries `depth`, `speed` and `foam` weight
  maps.
- World items have a **Simulation** tab drawn from their kind's settings.

## Build log

- Solver: `operandi-physics` `shallow*.rs`, its own modules behind the
  common solver interface (`shallow_solver.rs`, kind `shallow_water`).
  Staggered grid after Stelling & Duinmeijer (2003) as used by Jeschke &
  Wojtan (SIGGRAPH 2023): volume-conserving upwind depth fluxes limited
  per donor cell, momentum-conserving advection, implicit Manning
  friction, CFL substeps, open sides as a free outfall. Ground from top
  down rays on static colliders (`shallow_bed.rs`, nudged rays through
  mesh edges); bodies displace water as columns with a stiff
  Preissmann-like lift computed from the new depths in each step
  (`shallow_world.rs`), Archimedes and drag back on dynamic bodies
  (`shallow_bodies.rs`, through `carry.rs`). Foam from the shared
  `foam_field.rs`; the frame is a `WaterSurface` (`water_surface.rs`) and
  a water-surface `Grid`, so readers of water surfaces see it.
- Core: `physics/physics_shallow.rs` (the kind's defaults, start box and
  panel fields), one line in `physics_world_kinds.rs`. `WorldKind` gained
  `start_mesh` and `fields` (`WorldField`), shared with the World items
  branch.
- App: `items/physics_world_ui.rs`, one Simulation tab for every World
  kind; menu `menu.animate.dynamics.water.json`; Shift+N lists it.
- Tests: `shallow_tests.rs` (lake at rest, dam break against Ritter, open
  sides, sources, rain and soak, ground from colliders, moving post makes
  waves, surface mesh), `shallow_sim_tests.rs` (floating and sinking
  boxes, dropped box, save and resume), core
  `physics_shallow_tests.rs`, app `physics_world_ui_tests.rs`.
- Kinematic bodies listed in `ground` are moving ground: the bed is
  measured again every frame where they are (`ShallowRun::move_ground`).
  A source linked to a body rides on it (`ShallowSource::body`). The
  surface mesh shows open water's level under bodies (frame `lift`).
- Not built: the dispersive (Airy) wave part of Jeschke & Wojtan, ground
  under overhangs, liquid particles pouring into shallow water, a GPU
  path.
