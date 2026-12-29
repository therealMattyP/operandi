## What's new

- **Rigid bodies (Rapier):** a heavy weight on a light chain no longer swings
  higher than where it started.

## Build log

- Rapier's solver can't hold a chain of light links under a heavy weight at
  the usual substeps. The chain stretches (17 cm for 100 kg on 1 kg links),
  and pulling it back together adds energy: the weight swung 71 cm above its
  start.
- A frame now takes more substeps while a joint between two awake dynamic
  bodies has a large mass ratio: twice as many past 20:1, four times past
  400:1, at most eight times (`rapier_joints.rs` `mass_ratio_factor`).
  Measured on that chain from 10 kg to 1000 kg, it gains no energy.
- Test: `a_heavy_weight_on_a_light_chain_gains_no_energy`. It fails without
  the fix (+964 J).
- Cost: only scenes with such joints step more often. A chain under 100 kg
  takes twice the time.
- Newton's cradle on Rapier loses energy and gains none, so it is unchanged.
- Not hand-checked in the app.
