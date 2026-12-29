## What's new

- **Wireframe Opacity** starts at 20% in new views (it was 70%), and meshes
  you aren't working on start in **Wireframe**.
- **Viewport presets** keep the settings you changed. The rest follow the
  preset, and the pie and the **Display** menu now do the same thing.
- **Presets > Reset to** in **Viewport Properties** puts every setting back
  to the preset you're in. An asterisk after the preset's name shows that
  something differs from it.

## Build log

- Viewport presets (Jason 2026-12-29, branch wireframe-defaults):
  `view/preset_switch.rs` tracks the settings the user changed, by path;
  built-ins now hold all of Viewport Properties (`view_display.rs`
  `built_in`), which replaces "presets never touch lighting or background"
  (2026-12-22). Shading Style and Materials always follow the preset. Saved
  presets are applied whole. Choosing a preset twice in the Display menu no
  longer undoes it. Changes aren't remembered across a restart. Cycles
  Options are user preferences and stay out.
- `WIRE_OPACITY` is 20; Hidden Line keeps 70. Over a Cycles or Storm picture
  a Wireframe group's wire follows its opacity (`wire_group_over_picture`).
- Tests: `preset_switch_tests.rs`. Builds on #2820. Not hand-checked, no
  speed numbers.
