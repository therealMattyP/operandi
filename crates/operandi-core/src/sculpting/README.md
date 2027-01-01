# `sculpting/`: sculpting, multires and remeshing (core)

Sculpt brushes on meshes, the brush engine shared with painting,
multiresolution sculpting, vertex-map weight brushes, and Remesh (even
polygons, and Voxel Remesh to an all-quad surface).

## Start here

- `sculpt.rs`: the sculpting foundation (SC-01..SC-123), the biggest file.
- `brush_engine.rs`: tips and the dab spacing, shared with
  [`painting/`](../painting/README.md).
- `sculpt_blender/`: brush maths ported from GPL code (falloff curves, the
  brush plane, Kelvinlets, per-point brush rules), kept in its own module
  with its licence notice.
- `multires.rs`: multiresolution levels (provisional; open questions
  MR-Q01..Q08 in SPECIFICATION_QUESTIONS.md).
- `sculpt_clay.rs`: Clay's build-up (CLB-01..11).
- `sculpt_weights.rs`: Paint, Smooth, Scale Down, Erase, Set Value on
  weight maps.
- `remesh.rs`, `remesh_voxel.rs`: Remesh and Voxel Remesh. The quad
  remesher itself is in the [`operandi-remesh`](../../../operandi-remesh/README.md)
  crate.

## Testing

`sculpt_toolbox_tests.rs` (here), `tests/sculpt_*.rs`, `multires.rs`,
`paint_sculpt.rs`, `vertex_map_tools.rs`.

## Gotchas

- Sculpt strokes run on big meshes. Follow the "Fast drags" rules in
  AGENTS.md: touch only the points under the brush.
- Ported code must keep its licence header and an "Adapted from" line
  (CONTRIBUTING.md "Licences").
