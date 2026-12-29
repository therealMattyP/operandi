## What's new

- **Jelly**, a new Material Body type (Animate > Dynamics > Materials >
  Make Jelly): an elastic solid that wobbles, bounces and springs back to
  its shape. Presets: Jelly, Rubber and Foam.

## Build log

- Jelly Material Body type (Leo, 2026-12-24, branch physics-jelly-kind,
  for the popcorn scene). `ContinuumKind::Jelly` runs the physics crate's
  existing `MpmMaterial::Elastic` (MLS, position-based and graphics card
  alike); its own values are that material's defaults, and Rubber and
  Foam are Operandi's own starting points (PHYS-Q20). New saved data:
  `scene-features/jelly.feature`. Test: `physics_jelly.rs`. GUI QA item
  73, not hand-checked.
