## What's new

- A renderer kit can add its own choices to a Material's **Shading Model**.
  They show while the scene uses that renderer. Any other renderer, or
  Operandi without the kit, shades the Material as Principled and keeps the
  kit's settings.

## Build log

- `[[material]] renderer`, with `unused` and the fields' `after`
  (`kit_manifest.rs` `check_shading_model`, `materials/shading_panel/kit_shading.rs`).
  The render snapshot's materials get an optional `shader`. Tests:
  `kit_shading_tests.rs`, `snapshot_kit_shader_tests.rs`. Not built yet:
  textures on the kit's fields, several Materials at once.
