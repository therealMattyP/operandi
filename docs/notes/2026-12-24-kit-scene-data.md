## What's new

- **Kits can keep values in the scene.** They are saved and undone with it,
  and stay in it when the kit isn't installed.

## Build log

- Kit platform design step 2, section 2.4: `operandi.scene_data`
  (`operandi-core/src/scene_items/kit_scene_data.rs`), a new optional
  `Scene::kit_data`. The design asks for "one versioned record per kit";
  there is no separate version: the scene file's covers the format, and a
  kit that changes what it keeps can keep a number of its own.
- Importing a scene into another doesn't bring kits' values.
