## What's new

- **Hard edges.** Mark edges as hard with `hardedge.set` and smooth shading
  breaks there, with no vertex normal map needed. It shows in the views, in
  renders and in exports. `hardedge.set soft` takes the marks off and
  `hardedge.select` selects them. **Crease by Hard Edges**, under **Smoothing**
  in Properties, turns them all off.
- LXO scenes open and save with their hard edges.

## Build log

- keKit gap `hardedge.set`, rules KC-60 to KC-68 (branch hard-edge-map).
  `polygons/hard_edge_map.rs`: the map lives in `edge_sets` under a reserved
  key, like UV seams, so every edit carries it, and the commands. Scene
  feature `hard_edges`.
- `shading::corner_normal` leaves out the polygons hard edges cut off;
  `mesh_corner_normals` (Cycles, USD, bakes, exports) and the view
  (`gpu_scene.rs`) both use it. A point no hard edge touches is one lookup in
  a whole build, and a mesh without hard edges does no extra work.
- Freeze moves the marks to the small edges. LWO names them in its notes.
- Tests: `tests/hard_edge_map.rs` (the measured normals and edge counts),
  `hard_edges_are_a_hard_map_and_round_trip`,
  `the_view_shades_hard_edges_as_exports_do`.
- Not built, see `docs/questions/hard-edges.md`: the other modes, KC-63c, and
  Hard Edge Convert writing this map. There is no button yet. Not hand-checked.
