## What's new

- Cloth reads **restScale** on its points: below 1 the cloth wants to be
  smaller than modelled and pulls in like stretched rubber or shrink film,
  above 1 it grows. Tearing goes by the scaled length, so pre-stretched
  rubber tears and snaps back.
- A closed cloth holds the liquid inside it: a water balloon keeps its
  water and its size, and when it tears the rubber slides off and leaves
  the water whole. Liquid runs out through a cloth's tears and burnt holes,
  and a torn cloth with Pressure stops being blown up.

## Build log

- Cloth rest length as a value (PHYS-Q65, `docs/questions/cloth-balloon.md`;
  Leo, 2026-12-24, branch physics-cloth-hold, plan section 15).
  `cloth_drive.rs` reads `restScale` per point (0.05 to 20, default 1);
  `ClothRun::rest_scaled` scales the stretch, bend and tether lengths and
  the kept shape for that frame, so tearing and the strain limit go by the
  scaled length. Core lists it in `CLOTH_KNOWN`, starting at 1. Tests:
  `cloth_rest_scale_tests.rs`. GUI QA item 69, not hand-checked.
- Cloth that holds liquid (PHYS-Q63, same branch). `cloth_hold.rs`
  measures the liquid a closed, intact cloth encloses (vertical rays
  through the voxel columns, even-odd); `ClothRun::holding` puts its mass
  on the cloth's free points for the frame and the substep keeps the
  cloth's volume at least that (one-sided projection). Once torn, points
  marked `holding` move back out of the liquid as far as they went in,
  and no further than they moved inwards (`cloth_hold::keep_out`,
  `LiquidField::way_out`): the depth read jumps by up to a voxel where the
  liquid's surface flattens out, and a torn-off point was flung at
  330 m/s in slow motion. Fixes on the way:
  `ClothRun::cut` drops Pressure (a torn cube with Pressure drifted 31 cm),
  `ClothWalls::new` skips triangles on torn springs and burnt points, so
  liquid runs out through a tear, and a cloth wall pushes the liquid only
  with its motion across itself (a sheet sliding along itself dragged water
  at 0.10 m/s, now 0.009). Rubber peeling off the water it held is no
  wall for it (`cloth_hold::peeling`, `ClothWalls::new`): as a wall moving
  at the rubber's snapping speed it threw a popped balloon's water into
  spray. In a slow-motion pop at 2.5 mm voxels, 8 ms after the tear the
  water's fastest tenth moved at 0.13 m/s instead of 0.62 (restScale
  0.7), and at 0.26 instead of 0.73 (restScale 0.5). Tests:
  `cloth_hold_tests.rs`,
  `cloth_tear_tests.rs`, `cloth_liquid_tests.rs`. GUI QA item 70, not
  hand-checked. The water balloon clip itself is a scratch probe, not in
  the repo.
