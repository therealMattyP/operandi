## What's new

- Orbiting scenes whose meshes have UVs or textures, and scenes full of
  Instancer copies, takes less work from the graphics card. Nothing looks
  different.

## Build log

- Lean fill outputs for the rest (branch fill-lean-all, follows PR 2307):
  a full fill's opaque pass draws through `vs_fill_trim` (`TrimOut`:
  `FillOut` less `world` and the copy rows, 27 numbers a corner for 42),
  a slim fill's Instancer copies through `vs_fill_copy_inst`
  (`LeanCopyOut`, 29 for 42). `graphics/gpu.rs` `fill_entry`,
  `fill_pixel_entry`. Positions are `@invariant` as in PR 2307. Full
  fills' Instancer copies, glass, overlay and patches are unchanged.
  Tests: `fill_lean_tests.rs` `trimmed_outputs_draw_textured_items_the_same`,
  `lean_outputs_draw_instancer_copies_the_same`. Probe switches
  `OPERANDI_HUGE_FULL_CORNERS` / `OPERANDI_PERF_FULL_CORNERS`.
  Not hand-checked.
