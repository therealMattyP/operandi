# `geometry/`: the mesh and its storage (core)

The base area: the `Mesh` (points, polygons, maps, tags), its derived
topology, compact storage for big meshes, and copy-on-write sharing.
Everything else in core builds on this. It should depend on as little as
possible.

## Start here

- `mesh.rs`: `Mesh`, points and polygons, and `MAX_MESH_ELEMENTS`
  (100 million points or polygons).
- `polygon_kind.rs`: what a polygon is (face, subdivision cage, curve,
  patch).
- `component_modes.rs`: vertex, edge, polygon, item modes.
- `mesh_attributes.rs`: sparse authored attributes (missing entries stay
  missing, never zero).
- `normal_rows.rs`: compact vertex normal maps (`NormalRow`, 12 bytes a
  corner, no heap block for a triangle or quad) and `CornerRow`, the trait
  the corner-map helpers share.
- `topology_cache.rs`: the per-topology memo of `edges`, `edge_counts` and
  `validate`. Drag frames depend on it.
- `shared.rs`: copy-on-write sharing of big payloads between undo steps,
  live-tool bases and instances.
- `packed_mesh.rs`, `mesh_pack.rs`, `mesh_slot.rs`: compact storage of big
  meshes, in memory and in scene files. `packed_mesh/builder.rs`
  (`PackedBuilder`) builds a packed mesh directly, for importers.
  Reading a packed slot through `Deref` (`item.mesh.faces`) opens it;
  code that only looks should use `MeshSlot::read()`. Finding those
  readers: `mesh_slot::read_opens` counts hidden opens,
  `OPERANDI_TRACE_OPENS=1` prints each one's backtrace, and
  `record_open_sites` lists every reader by function (the app's
  `hidden_opens_probe` runs it over every command).
- `mesh_carry.rs`: `MeshCarry`, the one place that carries a mesh's extra
  data (UV maps, weights, normals, sets, labels) through polygon changes.
  Every field of `Mesh` and `MeshAttributes` is named there with no `..`,
  so a new field needs a rule before it builds. Step 1: whole polygons
  moved or removed (`FaceMap`, `carry_faces`). Step 2: Append
  (`mesh_carry/append.rs`; `append_mesh` calls it): map joins, UV id
  offsets, mesh-wide fields. Step 3: `carried_faces` (the same rules
  into a new mesh, copying only what stays; Polygon Remove) and
  `mesh_carry/subset.rs` (part of a mesh as a new mesh; Cut, Copy,
  Duplicate via `clipboard::subset`). Step 4: `mesh_carry/rebuilt.rs`
  (new polygons from old ones: `OutFace` donors and `CornerBlend`s,
  `PointOrigin::Copy`/`Average` for new points); the edge commands'
  `rebuild` and Polygon Subdivide call it. Old-vs-new checks reuse the
  random valid meshes in `mesh_carry/test_meshes.rs`.
- `slice_cut.rs`: the shared cutting engine of the Slice tools.
- `polygon_maths.rs`: polygon normal sums (Newell and cross sum), signed
  area and the ray-triangle test. Use these instead of a local copy.
- `heat_geodesic.rs`, `fxhash.rs`, `topology.rs`: helpers.

## Testing

`tests/packed_mesh.rs`, `mesh_slot.rs`, `shared_payloads.rs`,
`mesh_size_limit.rs`, `heat_geodesic.rs`, `one_point_polygon.rs`,
`no_keyholes.rs`.

## Gotchas

- **No keyhole polygons.** A polygon never repeats a point. Don't add code
  that makes, accepts or special-cases keyholes; importers convert
  them on the way in (`split_keyholes`).
- **Fast drags.** Don't build whole-mesh maps per frame. Put new
  topology-only results in `topology_cache.rs` instead of recomputing
  them, and prefer flag arrays (`Mesh::used_points`) to sets.
- Keep this area at the bottom: it shouldn't reach up into tools. The
  remaining upward link is the Solid Sketch data a mesh carries.

## See also

[DATA_MODEL.md](../../../../docs/DATA_MODEL.md) "Meshes".
