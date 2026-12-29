# `uv/`: UV maps and UV tools (core)

UV maps per mesh and the tools that write them: Project, Unwrap and Pack,
Relax, Peeler, Atlas, Box Transform, UV seams, UV symmetry, the transform
pipe in UV space, everyday UV commands and UV export (SVG/EPS).

The unwrap and pack maths is in the [`operandi-uv`](../../../operandi-uv/README.md)
crate; the UV editor UI is in the app's [`uv/`](../../../operandi-app/src/uv/README.md).

## Start here

- `uv_maps.rs`: the UV map list and the current map.
- `uv_tools.rs`: Unwrap and Pack (which polygons, seams and map).
- `uv_project.rs`, `uv_relax.rs`, `uv_peel.rs`, `uv_atlas.rs`,
  `uv_charts.rs`: the other ways to make UVs.
- `uv_edit.rs`, `uv_pipe.rs`, `uv_box.rs`: editing UVs in place and the
  transform pipe in UV space.
  Small proxy edits reuse retired UV row buffers and record which faces
  differ from the base. A retained scene keeps its own preview coordinates.
- `tangent_basis.rs`: tangent basis maps, by the MikkTSpace method.
- `uv_ops.rs`: everyday one-shot commands.
- `uv_errors.rs`: Select Error UVs, on every selected mesh.
  `uv_errors/pairs.rs` compares polygons (overlapping, stacked).
- `uv_seams.rs`, `uv_symmetry.rs`, `uv_export.rs`.
- `corner_uv.rs`, `primitive_uv.rs`, `planar_texture.rs`: UVs for new
  points, primitives and planar textures.

## Testing

`tests/uv_*.rs`, `tool_uvs.rs`, `new_point_uvs_measured.rs`,
`primitive_uvs.rs`.

## Gotchas

- Tools that add points must give them UVs too (`corner_uv.rs`), or seams
  appear after a bevel or extrude.
