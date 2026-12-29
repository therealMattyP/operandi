## What's new

- **Forces push whitewater**: Wind, Turbulence, Smoke Flow and the other
  forces push spray and bubbles; foam rides the liquid and is left alone.
  A force's body list can name the Whitewater item (the force tab lists
  Particles and Whitewater items now), and **Scale by Value** reads the
  whitewater's values.
- **New whitewater takes the liquid's values**: the mean of the liquid's
  values in the voxel it is made in.
- **Moving bodies push whitewater** ahead instead of swallowing it.
- A smoke source on a **liquid** with **Emit by Value** now emits by the
  liquid's values (it emitted nothing before).

## Build log

- Follow-up to the whitewater rules (B3). `whitewater.rs`: the substep
  loop is now outside the per-particle loop, so a substep's force pushes
  are taken for all particles at once (`ForceField::pushes_on_points`,
  probes of `PARTICLE_MASS`, 0.5 mg). `WhitewaterWorld` gains `forces`
  and `push`.
- A moving body: `Solid::push` in `whitewater_world.rs` projects a
  particle inside a body faster than 0.05 m/s to its surface and removes
  its velocity into the body relative to the body's surface velocity. A
  still body swallows spray as before.
- `ForceField::reaches` is no longer only for the gpu feature.
- A Smoke Flow force that reaches a whitewater makes it read the smoke,
  so it counts as reaching out (no whitewater-only remake).
- Tests: `whitewater_push_tests.rs` (physics). The force tab's new list
  entries are not hand-checked in the GUI.
