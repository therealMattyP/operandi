## What's new

- **Renders always match the Shader Tree.** A scene from an older build could
  render a saved copy of a material while the viewport showed its layers, and
  moving a textured object could switch between the two. The layers now always
  win, and opening such a scene names the materials that may look different.
- A scene with a damaged material copy opens from its layers instead of being
  refused.

## Build log

- MXG-Q12 answered by the maintainer: the layers are the material, the saved
  MaterialX copy shades nothing (branch layers-always-win).
  `materialx/saved.rs`: `Pins`, `surface` and `Scene::material_pins` are gone;
  `differences` compares on open. `persistence::load_with_changed_materials`
  hands the names to File > Open (notice), adding a scene file (its notes) and
  MCP `scene_load` (`materials_that_may_look_different`).
- The file's format is unchanged: saves still write the copy.
- Kept: files from before SPA-01 take today's reflection without a message.
- Not told: a Default Scene, a Reference mesh and a recovered autosave.
- Tests: `the_layers_win_over_a_saved_copy_that_differs`,
  `a_damaged_copy_opens_from_the_layers`,
  `imported_materials_live_in_the_layers` (every MaterialX example that
  imports), `opening_a_scene_whose_materials_may_look_different_says_so`,
  `scene_load_names_the_materials_that_may_look_different`.
- Not hand-checked.
