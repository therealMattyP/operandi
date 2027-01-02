# `painting_ui/`: 3D painting UI (app)

The app side of 3D painting: New Image and texture layers, the paint
tools (Airbrush, Paintbrush, Eraser), inks, the Paint layout, painting
preferences, painting in the UV view, the paint Image Viewer, painting
parts on sculpt brushes, and Mesh Paint. Core is
[`painting/`](../../../operandi-core/src/painting/README.md).

## Start here

- `painting.rs`: stage 1 (images, layers, commands, menus).
- `painting_brush.rs`: stage 2, the paint tools and their strokes in the
  view (the biggest file).
- `painting_clone.rs`: where Clone copies from, in both kinds of view.
- `painting_inks.rs`, `painting_layout.rs`, `painting_prefs.rs`,
  `painting_uv.rs`, `painting_viewer.rs`, `painting_sculpt.rs`: later
  stages, by feature.
- `mesh_paint_ui.rs`: Mesh Paint's placer; `mesh_paint_form.rs` is its Tool
  Properties; `mesh_paint_memory.rs` is what it remembers between uses.

## Testing

Many `painting_*_tests.rs`, driven through real frames and pointer
events. `painting_drive_tests.rs` runs the GUI checklist gestures;
`painting_speed_tests.rs` times a stroke's start.

## Gotchas

- Two images can be "the" image. `paint_target_image()` is the one a
  stroke paints: use it for anything that shows the paint.
  `current_image()` is what the image commands (Save Image, Invert…) work
  on: the image picked in Texture > Images, else the painted one.
- Painting is always built in (2026-12-11): no feature switch, no
  `#[cfg]` around it.
- While a paint tool is on, element highlighting must not draw
  (`painting_highlight_tests.rs`).
