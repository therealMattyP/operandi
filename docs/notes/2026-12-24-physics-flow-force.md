## What's new

- **Smoke Flow** forces (**Animate > Dynamics > Forces > Add Smoke Flow
  Force**) move things with a Smoke Domain's air: sparks and ash ride a
  flame's plume, and a jet of smoke blows particles, cloth, sand, liquid
  and bodies along. Older versions of Operandi can't open scenes that use
  one.

## Build log

- Smoke that pushes things (PHYS-Q50, `docs/questions/smoke-flow.md`;
  Leo, 2026-12-23, branch physics-flow-force, plan section 10, first
  part). `operandi-physics`: `ForceKind::Flow { domain }` pulls particles,
  cloth points, material points and liquid towards a Smoke Domain's air of
  the frame before (`Fields::flow`, `SmokeWorld::flow`), exactly over each
  substep so it never overshoots; dynamic bodies read the air around them
  once a frame (`Solver::read_air`, `SmokeWorld::air_around`); with
  Collide on, a point in a voxel that cloth, particles, material or liquid
  fill reads the air past them (`smoke_free_air.rs`, Leo's choice on PR
  2197). Core:
  force type Smoke Flow with Flow Domain (saved data:
  `scene-features/flow_force.feature`, `physics_forces::has_flow_forces`),
  Add Smoke Flow Force reads the picked or first Smoke Domain; forces now
  reach Material Bodies, liquid and smoke in scenes without bodies,
  particles or cloth. App: Flow Domain row, rising wisps in the viewport,
  Forces menu entry. Tests: `flow_force_tests.rs` (physics),
  `tests/physics_flow_force.rs` (core, 3). GUI QA item 67, not
  hand-checked.
