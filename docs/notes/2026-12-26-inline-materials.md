## What's new

- Renderer kits can put editable fields on **Material Ref**. Select a Material
  layer to edit the settings for its tag in the scene.

## Build log

- #2603, UIC-125/126. `kit_properties.rs`, `kit_material_map.rs` and
  `kit_property_ui.rs` bind shared rows to a renderer's string setting.
  Headless tests in `kit_places_tests.rs` cover two tags, undo and reopen.
  Manual check with the guide example remains open.

  1. Change **Radius** with a drag. Undo once, then redo and reopen the scene.
  2. Switch tags and renderers. Check that each keeps its own values.
  3. Check that a Material without a named group tag has grey fields.
