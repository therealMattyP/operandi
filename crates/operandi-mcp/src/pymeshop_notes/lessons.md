# Lessons (mistakes that come up)

- **Indices, not ids.** `mesh.polygons` hold point indices into
  `mesh.points`; when you build a new `Mesh`, add points first and keep
  the indices `add_point` returns.
- **Winding.** A polygon's front is the side its points run anticlockwise
  round. A closed mesh must wind consistently, or the op fails with
  "Nonmanifold edge or inconsistent winding": flipping only some polygons
  of a closed mesh is refused.
- **Degenerate polygons.** Three or more distinct points per face; a line
  or curve polygon needs its kind set (`kind="line"`), or points in a row
  are refused as a degenerate face.
- **Keep or replace.** Return `None` (or the same `mesh`) to keep
  everything the mesh carries; returning a new `Mesh` starts from nothing
  (copy maps over yourself, or use `mesh.copy()`).
- **Vectors are tuples.** `x, y, z = channels["offset"]`.
- **Maps are sparse dicts keyed by point index.** `mesh.weights["w"] =
  {i: value for i in range(len(mesh.points))}`.
- **UVs belong to polygon corners.** `mesh.uvs["uv"][poly][corner]`, one
  `(u, v)` per corner in the polygon's point order.
- **Inputs are in this item's space** already (the item the op sits on,
  not the input's own); don't apply their transforms again. They carry
  parts, kinds, UVs and vertex maps too, so `inputs[0].copy()` keeps them.
- **Lines don't render.** Line and curve polygons (`kind="line"`,
  `"curve"` ...) show in the viewport but a render draws only surfaces.
  For something visible in a render, build a thin strip or tube of faces
  along the line.
- **Presets and inputs.** `pymeshop_set_code` with `preset` loads a
  shipped example instead of `code`; a call with only `inputs` (no code or
  preset) is valid too and just relinks the op's input items.
- **Falloffs fade point moves for you.** Use `mesh.falloff` only for other
  things (maps, counts); moving points by it yourself fades them twice.
- **No files, no os, no getattr.** The sandbox refuses them; compute
  everything from the mesh and channels.
- **Ten seconds.** A run that takes longer is stopped; keep loops linear in
  the point count.
- **Look after writing.** `pymeshop_set_code` answers with `error` (a
  traceback with the script line) or the `result` counts; then
  `viewport_capture` to see it.
