## What's new

- Rigid bodies get **Linear Damping**, **Angular Damping** and **Gravity
  Scale**: motion and spin can die away as in air, and a body can float
  or feel only part of gravity.
- **LXO import** brings Modo's damping across.
- A Modo scene saved after a soft-body simulation plays the soft body's
  points as Modo computed them, through a new **Point Cache Playback**
  row that keeps the points in the scene file.

## Build log

- Body damping and gravity scale (`physics_items.rs`, scene features
  `body_damping`, `body_gravity_scale`): `BodyDesc` fields applied by
  Rapier (its own damping and gravity scale) and AVBD (velocities divided
  by 1 + step × damping, per-body gravity). Channels
  `bodyLinearDamping`, `bodyAngularDamping`, `bodyGravityScale`; command
  attributes `linearDamping`, `angularDamping`, `gravityScale`. Tests:
  `body_damping_tests` (both solvers).
- `lxo/dynamics_import.rs`: Modo's damping read as Bullet's share per
  second, -ln(1 - d); on a Modo-simulated check scene two springs now
  swing as in Modo's cache to 3 mm over 90 frames (LXOD-Q19). Soft
  bodies' settings and Affected by Gravity aren't measured and stay out,
  reported.
- Embedded point cache (`meshops/meshop_point_cache.rs`, scene feature
  `embedded_point_cache`): frames on `ItemCommon::point_cache`, packed
  like big meshes' points, found by content digest; the row checks the
  rest mesh as MDD Playback does. `lxo/sim_cache_import.rs` reads Modo's
  `mesh`/`tgroup` BAKE with its `3GRP`/`3SRF`/`VRTS` chunks into it.
  Tests: `a_cached_soft_body_plays_its_points_and_keeps_them_through_a_save`,
  `a_point_cache_refuses_a_mesh_that_changed`. Not yet: embedding or
  saving out an `.mdd` by command, Alembic and FBX point animation.
- Test: `modo_damping_comes_in_and_unmeasured_soft_bodies_are_reported`. Not checked in
  the app GUI.
