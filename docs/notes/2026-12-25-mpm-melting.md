## What's new

- **Melting** on the Material Body tab: sand, snow, soil and jelly can
  soften and flow when fire or hot smoke heats them past their **Melting
  Point**, and set again in their new shape when they cool: wax, chocolate,
  metal. Each point's start temperature is its **temperature** value,
  which rules can also read and write.

## Build log

- Melting (PHYS-Q63, units and defaults are provisional):
  `operandi-physics/src/mpm_melt.rs` (solid share from temperature,
  Maxwell relaxation of the elastic stretches, viscous melt stress, heat
  exchange with the hottest smoke and conduction between points), wired in
  `mpm_material.rs`, `mpm_world.rs` (beside swelling) and `stepper.rs`.
  Core: `physics/physics_continua_melting.rs` (settings, edits,
  scene-features check `material_melting`), app:
  `items/physics_continua_melting_ui.rs`. MLS only; the adapter leaves
  melting out for liquids and Position Based bodies.
- Tests: `mpm_melt_tests.rs` (6), core `tests/physics_continua_melting.rs`
  (6, one a fire under a wax block built from commands only),
  `melting_defaults_are_the_solvers`. Looked at in the app (a wax block
  on a hot plate melts into a puddle and drips over the edge); not
  rendered.
- Open: the material doesn't heat or cool the smoke or bodies, a molten skin under about two cells doesn't drip, coarse
  smoke heats unevenly, no graphics card path.
