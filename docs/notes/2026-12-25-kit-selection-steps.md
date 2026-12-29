## What's new

- **Kits can add selection rules to the Mesh Stack**: a kit's rule is in
  **(Add Selection)** beside **Select Border** and the others, with
  **Invert**, **Blend Mode**, **Convert From** and groups. See **Selection
  steps from a kit** in the guide.
- **A kit's click tool can select** points, edges, polygons or items, and
  switches to the matching selection mode.

## Build log

- `[[selection_op]]` (kit platform design 4.3, branch kit-selection-steps):
  `kits/kit_selection_op.rs`, `SelKind::Kit`; Python `_run_selection` in
  `operandi_mesh.py`. The falloff half of 4.3 is another PR.
- Saved as the type `operandi.kit.selop` with the rule's id, the kit's name
  and the values: scene feature `kit_selection_ops`. A scene without such a
  row saves the version it had.
- A step waits for the kit's answer; the green outline of a picked row only
  shows an answer that is already there.
- Event tools (4.2, tier 2) could only select by writing the whole mesh back,
  and couldn't change the selection mode or select items. The plan entry
  `select` does all three and leaves the mesh alone.
- Differs from the design: the key is `id`, as in `[[tool]]`, not `name`. The
  proof kit is a new example, `examples/kits/same_way`, not Select
  Conditional: that one is already built in, and no code from it is used.
- Tests: core `tests/kit_selection_steps.rs` and `kit_event_tools.rs`;
  `whole_mesh_tests.rs`; `a_kits_selection_step_with_the_app_program`.
- Not hand-checked in the app.
