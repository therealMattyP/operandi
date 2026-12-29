## What's new

- **Kits** can draw their items' lines, rings, points, labels and preview
  meshes in colours of their own. A selected item still shows the
  selection colour.

## Build log

- Per-primitive colour for kit item drawings (UIC-331, follow-up to #2024).
  `DrawPrimitive::color` (operandi-kit-api `interaction.rs`), checked in
  `kits/kit_draw_check.rs` (items only, `ColorRefused` for tools and
  widgets), drawn through `kit_item_draw/view.rs` `draw_color`. Tests:
  `only_item_drawings_take_a_colour_of_their_own_and_it_must_be_srgb`,
  `a_kits_own_colour_draws_unless_the_item_is_selected`,
  `a_mesh_colour_fills_the_points_that_have_none`,
  `kit_worker_runs_an_item_drawing_callback`. Not hand-checked (GUI
  checklist `docs/KIT_ITEM_DRAW_GUI_QA.md` steps 1 and 3).
