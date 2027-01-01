# `slicing/`: slices, booleans, Dicer and Drill (core)

Cutting tools: Loop Slice, Edge Slice, Polygon Slice, Axis Slice, Path
Slice (Pen, Primitive and Curve Slice share one cutter), Booleans
(through Manifold), Dicer, Solid and Axis Drill, and Edge Slice's support
edges.

## Start here

- `slice.rs`: Loop, Edge and Polygon Slice. The shared cutting engine is
  `geometry/slice_cut.rs`.
- `point_loop.rs`: Loop Slice's loop round one point, where the ring
  crosses one quad or none before a triangle or n-gon (a cone's tip).
- `path_slice.rs`: one Slice cutter shared by the path slices.
- `slice_solid.rs`: that cutter's Union, Intersect, Subtract and Add, for
  closed and open meshes. It cuts with Drill's polygon splitter; Manifold
  only joins outlines that overlap.
- `axis_slice.rs`: straight cuts along planes.
- `boolean.rs`: Union, Intersect, Subtract and Add with Manifold.
- `boolean_contact.rs`: whether a mesh passes through itself or only touches.
- `boolean_repair.rs`: Close Holes, for inputs that aren't closed solids.
- `boolean_retry.rs`: what to do where points and sides nearly fall together.
- `boolean_maps.rs`: weights, colours and morphs on the cut points.
- `boolean_smoothing.rs`: which kind the polygons get when a smoothed mesh is
  cut, so the drawn surface stays closed.
- `boolean_uvs.rs`: UVs on the walls when the cutter has none.
- `drill.rs`: Solid Drill and Axis Drill.
- `drill_open.rs`: drill cutters that enclose nothing: edge-on polygons and
  open surfaces.
- `drill_split.rs`: splits one polygon along cut lines, holes included.
- `box_cut.rs`, `section_fill.rs`: a box cut out of a render's triangles and
  its filled cut face, for section cuts. Works on open meshes and never
  edits one; `operandi-cycles/src/section_cut.rs` uses it.
- `dicer.rs`: cut a closed mesh into closed pieces.
- `support_edges.rs`: Edge Slice's Add Support Edges.

## Testing

`tests/slice_tools.rs`, `loop_slice_*.rs`, `path_slice_*.rs`, `slice_solids.rs`,
`axis_slice_cases.rs`, `booleans.rs`, `boolean_hard_cases.rs`, `boolean_close_holes.rs`, `drills.rs`,
`drill_open_cutters.rs`, `axis_drill_step.rs`, `dicer.rs`,
`section_cut_geometry.rs`.

## Gotchas

- Cuts that would leave a hole inside a polygon must split it into
  ordinary polygons (no keyholes).
- Manifold needs closed, well-formed input. Check what happens with open
  meshes before changing `boolean.rs`.
- The first build in a new worktree can fail in `manifold3d-sys` with
  "cmake configure failed"; delete its build output and build again
  (AGENTS.md "Git").
