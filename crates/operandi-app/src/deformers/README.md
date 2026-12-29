# `deformers/`: Deform tab and falloff UI (app)

The Deform toolbox tab and falloffs in the UI: falloff sections in Tool
Properties, falloff handles in the view, and the tests that drive Tweak,
the Deform presets and every falloff batch through real input. The
maths is in core's [`deformers/`](../../../operandi-core/src/deformers/README.md).

## Start here

- `deform_panel.rs`: the Deform tab (Element Move, the presets, Push,
  Smooth).
- `falloff_panel.rs`: falloff sections and their view handles.
- `kit_falloff_panel.rs`: falloffs from kits in the menu and in Tool
  Properties.

## Testing

`deform_tab_tests.rs`, `falloff_panel_tests.rs`, `falloff_batch*_tests.rs`,
`tweak_tests.rs`, `soft_move_falloff_tests.rs`,
`surface_tool_states_live_tests.rs`, `weights_distortion_tests.rs`.

## Gotchas

- Nothing else in the app uses this area, which makes it a safe place to
  start learning the app's structure.
