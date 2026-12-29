# `materials/`: Shading tab and display shading (app)

The Shading tab (the shader tree in the UI), material and gradient
properties, Set Material, editor colour tags, and the per-style colour
formula the viewport uses for each display style. The data is core's
[`materials/`](../../../operandi-core/src/materials/README.md).

## Start here

- `shading_panel.rs` with `shading_panel/` (`events.rs`, `layer_rows.rs`,
  `channel_rows.rs`, `locator_rows.rs`, `menus.rs`, `properties.rs`,
  `commands.rs`, `widgets.rs`): the Shading tab, split by job.
- `shading_panel/multi_layer.rs` and `shading_panel/gang.rs`: several
  selected layers edited at once (shared block, a section per type,
  "(mixed)", one undo step).
- `display_shading.rs`: how each viewport display style colours a
  surface. One formula, written for the CPU and for the GPU.
- `material_layout.rs`: where Material rows go in Properties.
- `material_rename_dialog.rs`: Rename Material on a material group. Use
  the tree’s inline Rename action for a label edit.
- `gradient_ui.rs`, `polygon_material_dialog.rs`, `editor_color_ui.rs`.

## Testing

`shading_panel_tests.rs`, `multi_layer_edit_tests.rs`,
`display_shading_tests.rs`, `material_editing_tests.rs`,
`polygon_material_tests.rs`,
`shading_panel/channel_light_tests.rs`.

## Gotchas

- `display_shading.rs`'s CPU formula and the GPU shader must match; the
  tests render both.
