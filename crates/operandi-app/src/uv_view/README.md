# `uv_view/`: a view in UV space (app)

Any view can show UV space instead of 3D (View > UV View): U right, V up,
the 0-1 tile as the texture's home. The owner file `../uv_view.rs` draws
the active mesh's UV map and handles selection there; this folder's
`tools.rs` runs Element Move, Smooth and Slide in a UV view.

- `uv_shown.rs` says which mesh and selection the view uses: with a Mesh
  Stack the step the 3D view shows, not the Base Mesh. Ask it, never
  `editor.scene` directly.
- `uv_cache.rs` keeps the map's polygons, seams, wire and overlays per
  mesh version, so frames that change nothing don't work them out again.
  For small edits on a fully mapped mesh, `uv_patch.rs` updates the moved
  polygons and their edge users. Two previews of the same base use the
  union of their changed faces, including faces that moved back. Wire and
  seam layers upload the affected segment ranges. A change in seam
  classification, such as sewing a seam, uses the full geometry builder.
- `uv_layers.rs` turns them into GPU layers and `uv_gpu.rs` draws those
  inside egui's render pass; without a graphics card the view falls back
  to egui shapes for the polygons in view.
- `uv_islands.rs` tells islands apart: open edges (the islands' outline)
  are a `borders` layer a little wider than the wire, patched like the
  seams, and the Islands toggle tints each island its own colour.
- `tool_view.rs` decides whether a transform tool works in the UV view or in
  3D: the view under the pointer, the one clicked last, or the one pressed.
- `uv_grid.rs` paints the backdrop: the grid from -1 to 2 (or the whole view
  with Fill Grid), the axes, their numbers and the tile numbers.
- `uv_header.rs`: the header's map button and switches; the ones that don't
  fit go into its "»" menu.
- `uv_pointer.rs`: the pointer over the view (the mode's, or a tool's).
- `speed_tests.rs`: regression tests and the opt-in big-mesh speed probe.

See [`uv/`](../uv/README.md) for the UV editor and tools.
