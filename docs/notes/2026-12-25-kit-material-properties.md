## What's new

- **Material Ref** can now show a kit's buttons for the selected Material.
  A kit can open its editor for that layer without asking you to pick it again.

## Build log

- #2502, branch kit-material-properties. Added `target = "material"`,
  optional `renderer` and button `material_context` in `kit_properties.rs`
  and `kit_property_ui.rs`. `ShaderTree::material_group_for_layer` reads
  the nearest group through folders. No changes to scenes or rendering.
  Tests cover manifest validation, masks, selection, renderer filtering and
  Python command arguments. Not hand-checked.
