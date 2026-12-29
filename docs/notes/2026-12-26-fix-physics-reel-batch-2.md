## What's new

- A simulation rule's `near(Item)` (and `posx()`, `posy()`, `posz()`) now
  follows an item the same solver simulates: a dynamic body where it is
  now, and a cloth or soft body as the middle of its points has moved.
  Before, it kept measuring to where the item started.
- A soft body or cloth on a finely cut collider whose **Collision Shape**
  is **Mesh** simulates several times faster.

## Build log

- #2515: `RulePoint::follows` (`rules.rs`) says how the simulation moves a
  point's item; core fills it (`physics_rules_adapter.rs` `follows`) for a
  dynamic body and for a cloth (its points' centre at the start). The
  steps hand rules the bodies as they stand and, through
  `Fields::with_centres`, the centre of each cloth a rule follows.
  `dist()` still names a rigid body; the guide says so and points to
  `near()` for a soft body. Tests:
  `physics_reel_rules::near_follows_a_rigid_body_the_simulation_moves`,
  `near_follows_a_soft_body_the_simulation_moves`.
- #2533: `cloth_mesh_spans.rs`. Each cloth triangle was tested against
  every mesh triangle under it (three quarters of the time on a
  55,000-polygon collider). Where every mesh triangle there is smaller
  than the cloth triangle's shortest side, the mesh corner nearest the
  triangle's plane (inside it) gives the place to measure from; a coarser
  mesh still takes the full test. A soft ball on a 55,225-polygon
  collider: 5.1 s before, 1.1 s after (box shape 0.07 s; about 0.6 s of
  it is building the mesh shape, which a rigid ball pays too). Test:
  `physics_reel_mesh::a_soft_ball_rests_on_a_finely_cut_mesh_as_on_a_coarse_one`.
- Not in this batch: #2514 (soft ball into sand) and #2534 (pieces flung
  by a soft body). #2514 is narrowed down but not fixed; #2534 didn't
  happen in any rebuilt scene.
- Not hand-checked in the app.
