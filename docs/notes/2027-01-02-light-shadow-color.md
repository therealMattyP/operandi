## What's new

- Lights have a **Shadow Color** under **Light Material**. You can key it, it comes in from LXO files, and renderer kits can use it to tint the light's shadows. Cycles and the 3D view still draw every shadow black.

## Build log

- `LightStored.shadow_color` was imported and saved but had no row. Now `LightEdit::ShadowColor`, the `shadowColor` channel (keys, `item.channel`), the row in `camera_light_ui.rs` `shadow_color_row`, and `shadow_color` in MCP's `light_set`. Keyed `shadCol` curves import.
- Renderers get `shadow_colour` in the render snapshot (ORS) and `shadow_color` in `operandi.scene.snapshot`. Tests: `shadow_color_edits_undo_and_save`, `the_kit_snapshot_and_ors_describe_every_light_alike`, `light_rows_through_commands_match_direct_edits`, `light_material_colour_keys_keep_their_channel`.
- Not built: Cycles and the viewport. Cycles has no shadow color of its own; a light split in two (one casting shadows, one not) gives it, in `scene_lights`, which needs its split first.
