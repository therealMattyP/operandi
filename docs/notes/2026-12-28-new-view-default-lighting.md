## What's new

- **Quality view**: new views are lit by the built-in light and the
  environment only, so the light every new scene comes with no longer
  brightens your model. To see the lights you place, set **Lighting Source**
  to **Scene** or **Scene + Environment**.
- **Lighting Source > Default Viewport** is now the built-in modeling light
  alone, without the scene's lights or the environment.

## Build log

- New views start on Default + Environment instead of Default Viewport (the
  maintainer, 2026-12-28; replaces the starting value from #2143).
  `view/advanced_view.rs` `STARTING_LIGHTING`. The built-in presets still
  leave lighting alone, and now also keep a ticked Show Scene Lighting.
  Default Viewport means the modeling light alone (the maintainer, same
  day); a ticked Show Scene Lighting now reads as Scene + Environment, which
  is what it already drew. Simplified Modelling uses Default Viewport, so it
  loses the environment too. Saved looks keep the source they were saved with. Tests:
  `new_views_start_without_the_scene_lights`,
  `presets_keep_show_scene_lighting`. Not hand-checked.
