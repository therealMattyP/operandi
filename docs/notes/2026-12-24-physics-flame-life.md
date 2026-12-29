## What's new

- A Smoke Domain's **Flame Life** makes a fire's flame last: the air
  carries it on and it fades over that many seconds, so a thin burning
  sheet shows as tongues of flame and a burst of fuel as a filled
  fireball. Heat, smoke and the air move as before. 0 (the default) shows
  the flame only where fuel burns. Older versions of Operandi can't open
  scenes that use it.

## Build log

- Fire Flame Life (PHYS-Q62, `docs/questions/fire.md`; Leo, 2026-12-24,
  branch physics-flame-life). `FireSettings::flame_life`, 0 off: the flame
  is carried with the air (a fourth advected channel, also on the graphics
  card) and keeps e^(−h/life) of itself a step plus 1 − e^(−h/life) of the
  step's burning; `burn()` returns the step's burning for the expansion, so
  only the flame changes. Saved data: `scene-features/flame_life.feature`
  (`physics_smoke::has_lasting_flame`). The match clip's flare became a
  filled fireball and its later flame one tongue from the head (scratch
  renders at 0.2 mm). Tests: `flame_life_tests.rs` (physics, 4),
  `tests/physics_flame_life.rs` (core, 3). GUI QA item 66, not hand-checked.
