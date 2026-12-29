## What's new

- **Painting with two or more textures:** the UV view now shows the image
  you are painting, not the one last clicked in **Texture > Images**.
- **File > Save Image** and **Save Image As…** show the name of the image
  they save.
- After **Add Color Texture** (or Mask, Displacement or **Flatten Layers**),
  **Save Image** follows the layer you paint. An image picked in one scene no
  longer carries over to another.

## Build log

- Jason's painting checks, 2026-12-27. The UV backdrop and the paint tools'
  status line use the new `paint_target_image()`; `current_image()` (an
  Images pick, else the paint target) is left to the image commands, and
  `painting_menus` puts its name in the entries. `run_add_texture` and
  `run_flatten` used to pick the new image without saying so; they clear the
  pick now. The pick moved to `DocImages`, which travels with its scene tab.
  Tests: `the_uv_backdrop_shows_the_image_the_brush_paints`,
  `save_image_names_the_image_it_writes`,
  `a_new_texture_is_not_an_images_window_pick`,
  `an_images_pick_stays_with_its_scene`. Not hand-checked.
