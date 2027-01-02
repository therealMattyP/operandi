# `edges/`: edge tools (core)

Edge Bevel and Chamfer, Edge Extend and Extrude, Add Loop and Add Point,
Slide, Relax, Edge Weight (crease), Edge Zip, Diagonal Re-Direct, Bridge,
Chamfer Edit and the one-shot edge commands.

## Start here

- `edge_bevel.rs` → `edge_bevel_junctions.rs`: Edge Bevel / Chamfer. The
  junctions file (3,600 lines) builds the corners where bevelled edges
  meet; most bevel bugs end up there.
- `edge_bevel_corner_surface.rs`: where the points inside a corner of three or
  more rounded strips go (EBK-10..13); the junctions file lays out the polygons.
- `edge_bevel_folds.rs`: where a bevel wider than the gaps between packed
  points would make a polygon beside the strips cross itself, those points
  close to one.
- `edge_chamfer_mitering.rs`: Edge Chamfer's Mitering (support lines beside
  the finished chamfer; Edge Bevel's own ring is in `edge_bevel.rs`).
- `edge_chamfer_rim.rs`: Edge Chamfer on open rim edges (Boundary Extend's
  flaps).
- `edge_bevel_shading.rs`: Edge Bevel's Clean Shading (fixed normals beside
  the bevel).
- `edge_commands.rs`: the one-shot edge commands (ME-C01..C13).
- `edge_split.rs`: Split with Gap and Cap Sections (also the Mesh Stack
  step).
- `fill_grid.rs`: Fill Quads' Grid Pattern (FQ-01, FQ-03, FQ-04, FQ-06).
- `edge_insert.rs`: Add Loop and Add Point.
- `edge_extend.rs`, `edge_extrude.rs`, `edge_slide.rs`, `edge_relax.rs`,
  `edge_crease.rs`, `edge_zip.rs`, `diagonal_redirect.rs`.
- `edge_slide_duplicate.rs`: Slide's Duplicate (a copy slid off the
  edges, cut into the rails through `edge_insert.rs`).
- `bridge.rs`, `bridge_editor.rs`, `bridge_commands.rs`: Bridge;
  `bridge/bridge_curve.rs` joins a face to a curve (#1868).
- `edge_chamfer_stop.rs`: Edge Chamfer's Stop At Edge, the Offset at which
  the whole chamfer is held.
- `chamfer.rs`: Chamfer Edit (rework an existing bevel's width and shape).
- `unbevel.rs`: Unbevel (UNB-xx): takes a bevel back into a sharp edge.

## Testing

- Many focused files: `tests/edge_bevel*.rs` (about 18 of them),
  `edge_commands.rs`, `fill_grow_quads.rs`, `edge_insert.rs`, `edge_extend_*.rs`,
  `edge_slide_measured.rs`, `edge_slide_duplicate.rs`, `bridge*.rs`,
  `chamfer*.rs`.
- `cargo test --locked --workspace -- edge_bevel` runs the bevel family.

## Gotchas

- No keyhole polygons: an edge tool that would leave a hole inside a
  polygon splits it into ordinary polygons. `tests/no_keyholes.rs` checks
  every command.
- Edge Bevel corner patterns are specced case by case (EBC-xx IDs). Add a
  test for the exact corner before changing `edge_bevel_junctions.rs`.
