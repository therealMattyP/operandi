## What's new

- A Smoke Domain's **Flame Speed** lets a flame run on through fuel beside
  it: a gas layer, a puddle or a trail of fuel lit at one end now burns
  along from there instead of only where it was lit. 0 (the default)
  keeps fires as they were. Older versions of Operandi can't open scenes
  that use it.

## Build log

- Fire Flame Speed (PHYS-Q66, `docs/questions/fire.md`; found by the test
  scenes, branch physics-flame-speed). `FireSettings::flame_speed`, 0 off;
  `smoke_flame_speed.rs` heats cold fuel next to a burning voxel each step,
  after `burn()` and before the fade. It runs with the burning on the CPU,
  so also when the graphics card carries the air. Saved data: `scene-features/flame_speed.feature`
  (`physics_smoke::has_flame_speed`). Tests: `flame_speed_tests.rs`
  (physics, 5), `tests/physics_flame_speed.rs` (core, 3). GUI QA item 74,
  not hand-checked.
