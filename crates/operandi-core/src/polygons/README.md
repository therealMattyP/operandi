# `polygons/`: polygon and vertex tools (core)

The Polygon and Vertex tabs' geometry: Bevel, Extrude, Inset, Smooth
Shift, Spike, Twist Bevel, Subdivide, Triple, Quadruple, Merge, Collapse,
Remove, Make, Split, Spin, Align, Flip, Unify, Reduction, Detriangulate,
Mesh Cleanup, Set Part and Set Material, vertex normals, the vertex
commands, Straight Skeleton and Smart Inset. Also the keyhole rule's
helpers.

## Start here

- The common shape is `<tool>.rs` (pure geometry: build a candidate mesh
  from the input) plus, for numeric tools, `<tool>_editor.rs` (the
  session: settings, preview, Apply). History belongs to the `Editor`.
- Biggest and busiest: `bevel.rs` (+ `bevel_editor.rs`, `bevel_weld.rs`,
  `bevel_profile.rs`), `polygon_subdivide.rs`, `vertex_commands.rs`,
  `smooth_shift.rs`, `extrude.rs` / `live_extrude.rs`
  (`extrude_curve_ribbon.rs`: Extrude on a curve, #1868).
- `cdt_triangulate.rs` plans shared edge cuts and face replacements for the
  CDT command and Mesh Stack operator. `convex_partition.rs` computes its
  convex pieces.
- `keyholes.rs`: `split_keyholes` and the "no keyholes" rule.
  `polygon_merge.rs` has `hole_free_pieces`, which splits a polygon with
  a hole into ordinary polygons.
- `polygon.rs`: older boundary-region edits (`cap_edit`) shared by Bevel
  and Extrude.
- `polygon_tags.rs`: the four kinds of polygon tag (material, part, ...).
- `reduction.rs` + `reduction_qem.rs`: Polygon Reduction (quadric error
  for general meshes).

## Testing

Most tools have their own `tests/<tool>*.rs` (for example
`polygon_bevel_measured.rs`, `extrude_clean_spec.rs`,
`smooth_shift.rs`, `polygon_subdivide.rs`, `polygon_reduction.rs`).
`scripts/check-fast.sh <tool>` runs one.

## Gotchas

- **No keyhole polygons.** A tool that would leave a hole inside a polygon
  splits it with `hole_free_pieces` (or two bridges per hole).
  `tests/no_keyholes.rs` runs every command and fails if one makes a
  keyhole. Don't add code that makes, accepts or special-cases them.
- Geometry functions here never touch history or the scene directly;
  they return a candidate and the editor commits it. Keep it that way,
  so preview and drop can't disagree.
- Some files describe "measured" behaviour from specs. Before changing
  output, find the spec ID in the header and its test.
