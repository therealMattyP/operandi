## What's new

- **Kits can add falloffs**, with values in Tool Properties and handles in
  the 3D view. They are in the **Falloff** menu, mix with other falloffs,
  and shape Mesh Stack operations too. See **Falloffs** under the kit pages
  of the guide.

## Build log

- `[[falloff]]` (kit platform design 4.3, branch kit-falloffs):
  `kits/kit_falloff_decl.rs` (the table), `kits/kit_falloffs.rs`
  (`Falloff::Kit`), `kits/kit_falloff_weights.rs` (the call and its memory),
  `kits/kit_falloff_handles.rs`; `editor/preview_falloff.rs`;
  `meshops/meshop_kit_falloff.rs`; `commands/kit_falloff_line.rs`; the kit's
  process `operandi-kit-host/src/evaluation.rs`, `tool_meshes.rs`; Python
  `operandi_mesh.py` (`_run_weights`); the app
  `deformers/kit_falloff_panel.rs`, `viewport/kit_falloff_view.rs`,
  `items/mesh_stack_kit_falloff_ui.rs`.
- One call weighs a whole mesh. A drag with a tool asks nothing new; a
  changed value shows the last weights until the new ones are there. Drop,
  Apply, scripts and Mesh Stack operations wait.
- While a kit is off its falloff is left out, and the scene keeps its
  values. A Mesh Stack operation says so.
- The Falloff pie has no empty place, so a kit's falloff isn't in it. A
  kit's own pie can hold `Falloff falloff.kit.<kit>.<falloff>`, and so can
  a pie a person edits.
- `meshop.falloffAdd` takes a kit falloff's name, `meshop.falloffSet` has
  `values`, `tool_run`'s `falloffs` take one too.
- Example kits: `examples/kits/box_falloff` and
  `examples/kits/random_falloff` (Yoshiaki Tazaki's RandomFalloff, MPL-2.0;
  it draws the same weights as the built-in Random falloff).
- Tests: core `tests/kit_falloffs.rs`, `tests/kit_falloffs_stack.rs`;
  `whole_mesh_tests.rs`; app `deformers/kit_falloff_tests.rs`;
  `a_kits_falloff_with_the_app_program`.
- Not built: keyframes on a kit falloff's values, weights that change with
  time, drawing one with a drag when it is picked.
