# `painting/`: 3D painting (core)

Painting images on meshes: paintable images and their texture layers,
brush strokes, tips and the Tablet Nozzle, inks and the Curve Constraint,
the Lasso falloff, starter brushes, Geometry to Brush, painting parts on
sculpt brushes, and Mesh Paint (stamping meshes onto a surface).

3D painting is a default feature (`painting`); most files here only build
with it. The pixel work (images, blend modes, PSD) is in the
[`operandi-paint`](../../../operandi-paint/README.md) crate; the UI is the
app's [`painting_ui/`](../../../operandi-app/src/painting_ui/README.md).

## Start here

- `paint.rs`: stage 1, images, texture layers made for them, the paint
  target and image commands.
- `paint_stroke.rs`: stage 2, brush strokes on a mesh's image (the biggest
  file).
- `paint_tips.rs`, `paint_inks.rs`, `paint_lasso.rs`, `paint_sculpt.rs`,
  `paint_geometry_brush.rs`, `paint_starters.rs`: later stages, named by
  feature.
- `mesh_paint.rs`: Mesh Paint and Mesh Paint Instance.

## Testing

- `tests/paint_*.rs` (images, inks, strokes, tips, tools, uv, sculpt,
  identity), `mesh_paint_spec.rs`.

## Gotchas

- Painting is always built in (2026-12-11): no `painting` feature, no
  `#[cfg]` around painting code.
- Spec IDs are PNT-xx.

## See also

[PAINTING_STATUS.md](../../../../docs/PAINTING_STATUS.md).
