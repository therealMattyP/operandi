## What's new

- Stones and other small bodies no longer fall out of a turning mesh drum
  or mixer. In a 400-stone mixer test, Rapier lost 359 stones in the
  first second; now it loses 9. AVBD lost 188 in two seconds; now it
  loses 1.
- AVBD no longer crashes when a corner of a body lands exactly on the
  edge between two triangles of a mesh.

## Build log

- Rapier: a pair's contacts were recycled while the bodies moved less than
  5 cm against each other, but on a mesh the body reaches new triangles in
  that distance. Mesh and convex-decomposition colliders now get the
  contact hook, and pairs with hooks are never recycled.
  `rapier_solver.rs` `build_collider`, `setup.rs`
  `ColliderShape::is_composite`. Test:
  `a_turning_mesh_drum_keeps_its_stones` (both solvers).
- AVBD: a small body that moves more than its own thickness in a substep
  near another collider makes the frame take more substeps (doubling, at
  most 8 times). A pebble that lands on a corner spins faster than the
  linearised contact rows can follow, and it passed a wall one triangle
  thick. This only applies to scenes without joints, because joints keep
  the stiffness of the scene's own substep. Bodies moving more than 10
  times their thickness in a substep are left to the fast-body handling.
  `avbd_substeps.rs`, `avbd_solver.rs` `substep_factor`. The same test
  covers it.
- AVBD: Parry returns no normal when two shapes touch exactly. The bounce
  pass now skips such a point; before, its NaN reached the kinematic drum
  and crashed the step. `avbd_restitution.rs` `apply`. Test:
  `a_contact_without_a_normal_bounces_nothing`.
- Open points:
  - Rapier: small stones under the pile are still pressed through a still
    mesh wall (23 of 400 in 2 s). Its soft contacts give more as the stone
    gets lighter. Stiffer contacts would help (120 Hz cut it to 4), but
    that is a scene-wide setting.
  - AVBD: a degenerate contact still stops its body in the solve for that
    substep, as on `main`. A real contact in its place makes a 3 mm kernel
    placed exactly on the floor sink 0.3 mm, past the start-contact
    tests' limit.
  - AVBD's fast-body tests fail at 32 substeps on `main` too.
  - Mesh edges give tilted contact normals.
  - Not hand-checked in the app.
