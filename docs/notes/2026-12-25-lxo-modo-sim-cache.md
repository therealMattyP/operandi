## What's new

- **LXO import** brings in Modo Dynamics: rigid bodies, the Dynamics
  solver, Hinge, Point and Spring constraints and Linear and Radial forces
  become Operandi physics items.
- A Modo scene saved with its simulation plays back exactly as Modo
  computed it, as position and rotation keys; its solver comes in
  switched off, and switching it on simulates in Operandi.

## Build log

- `lxo/sim_cache_import.rs` reads Modo's `BAKE` chunks (world position
  and rotation matrices per frame) into keys through `bake_track`; keyed
  bodies keep their own keys. Soft-body point caches are reported, not
  imported.
- `lxo/dynamics_import.rs` translates the `re…` body channels and the
  solver, constraint and force items, only as far as measured in Modo
  (docs/questions/lxo-modo-dynamics.md, LXOD-Q01..Q10 and Q21..Q25
  with sources): forces act as strength × fps / physics rate N, Radial
  pulls in for a positive strength, Drag slows every body alike at that
  rate per second, a positive hinge angle turns Body B about -Z, density
  is kg/m³ and spring stiffness N/m, impulse on wake is a start velocity,
  the Plane shape is endless through the item centre (here a 1 km box
  locator under the plane mesh, a stated difference, LXOD-Q12). Stress
  Break and the hinge motor's Max Force are impulses per physics step (×
  the physics rate), the motor's speed is rad/s. Pin comes in as Fixed,
  Slide Hinge as Custom (move and turn about X, its limits mirrored). A
  round Smooth Radial Falloff on a force becomes Operandi's Sphere falloff
  with the Smooth curve (LXOD-Q26).
- Not imported, reported (LXOD-Q11..Q18): Wind, Vortex and Turbulence
  (measured, no Operandi counterpart), torque impulses (measured, needs
  the body's inertia), wake rules, constraints under a parent, soft
  bodies, dynamic curves, shatter, compounds and glue, damping,
  stickiness, Curve Force, other falloffs, Newton.
- Tests in `tests/lxo_animation.rs`. Not checked in the app GUI.
