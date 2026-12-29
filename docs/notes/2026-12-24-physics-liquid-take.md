## What's new

- A liquid can start empty (**Fill Mesh** off) and **take in** particles,
  grains or a closed cloth whose value a rule sets, so a water balloon
  bursts or ice melts into water. Older versions of Operandi can't open
  scenes that use it.

## Build log

- Liquid that takes other elements in (PHYS-Q51,
  `docs/questions/liquid-take.md`; Leo, 2026-12-23, branch
  physics-liquid-take, on physics-flow-force, plan section 10, second
  part). `operandi-physics`: `FlipDesc::takes` (`FlipTake`, `flip_take.rs`)
  turns particles and material points with a value above 0 into liquid
  particles and fills a closed cloth's inside with liquid where there is
  none (`flip_seed::fill_inside`). Core: Fill Mesh, Take In From and Take
  In by Value on liquids (saved data: `scene-features/liquid_take.feature`,
  `physics_continua::has_liquid_takes`). App: the Material Body tab's Take
  In section. Tests: `flip_take_tests.rs` (physics, 6),
  `tests/physics_liquid_take.rs` (core, 3). GUI QA item 68, not
  hand-checked.
