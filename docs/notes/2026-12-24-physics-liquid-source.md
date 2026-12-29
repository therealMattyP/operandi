## What's new

- A liquid's **Keep Full** turns its mesh into a tap or a nozzle: the mesh
  stays full of liquid, and what leaves it at its Start Velocity pours on,
  from **Keep Full Start** to **Keep Full End**. Older versions of Operandi
  can't open scenes that use it.

## Build log

- A liquid source: Keep Full (PHYS-Q61, `docs/questions/liquid-source.md`;
  Leo, 2026-12-24, branch physics-liquid-source, plan section 15). Physics
  `flip_source.rs`: `FlipSource` (box, ball or closed mesh, velocity, start
  and end frame) tops up every voxel of its shape, swept back against its
  velocity over the step, to a full voxel's particles and gives them its
  velocity; a moving source holds its faces at that speed after the
  pressure solve, so a nozzle pours its area times its speed (within 5 %).
  Core: a liquid's Keep Full, Keep Full Start and Keep Full End (saved data:
  `scene-features/keep_full.feature`, `physics_continua::has_keep_full`;
  channel `continuumKeepFull`). App: the three rows under Behaviour. Tests:
  `flip_source_tests.rs` (physics, 7), `tests/physics_liquid_source.rs`
  (core, 4). GUI QA item 72, not hand-checked.
