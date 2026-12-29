## What's new

- A snowball thrown at a wall no longer bounces off whole like rubber: it
  breaks, a patch stays stuck on the wall and the rest falls in clumps.
  Packed snow gets stiffer but not stronger in tension, and sticky snow is
  held against sliding down a wall as well as against coming away. New
  snow starts at Hardening 10 again (it was 7); bodies saved with 7 keep
  it.

## Build log

- Test-build finding (2026-12-26): the snowball probe (10 cm ball, 4 mm
  points, Hardening 10) at 6 m/s left 0 % on the wall. Two causes:
  `snow_yield` (`mpm_material.rs`) let packed snow hold a stretch as far
  as fresh snow at up to 55 times the stiffness, so the ball sprang back
  whole; and `stick` (`mpm_world.rs`) only resisted motion away from a
  body, so a patch slid down the wall.
- Fix: the critical stretch shrinks by the hardening factor
  (`snow_hardening`), and adhesion the hold doesn't spend pulling back
  resists sliding. Same in Position Based (`mpm_pb.rs`) and on the card
  (`mpm_gpu.wgsl` `settle` and `stick_gap`, new `law_c` = hardening).
- Probe after: Hardening 10 leaves 15 % on the wall at 6 m/s and 6 % at
  15 m/s (bursts into many clumps); 9: 10 %, 8: 4 %, 7: 0 % at 6 m/s, so
  `NEW_SNOW_HARDENING` is back at 10.
- Tests: `packed_snow_is_no_stronger_in_tension`,
  `snow_stays_on_a_wall_and_sand_slides_down` (MLS),
  `a_snowball_leaves_a_patch_on_the_wall`.
- Open: a Position Based snow block 6 cm thick shears off inside before
  the wall hold matters, so the wall test is MLS only. Domain walls still
  don't hold snow. Not looked at in the app or rendered.
