## What's new

- **Edge Chamfer's Stop At Edge** now stops the whole chamfer where its new
  points first meet, or where one reaches the end of its edge. It used to
  stop each point at the far end only, so polygons crossed over, or it
  refused. Points that meet there become one, with **Auto Weld** on or off.
- **Edge Chamfer's arrow** points out of the shape, like Edge Bevel's. Pull
  it outward for a wider chamfer.

## Build log

- #2593, spec CSE-01..13 and CSE-20..23. `edge_chamfer_stop.rs` works out
  the Offset at which the chamfer is held; `chamfer_room` in
  `edge_bevel_junctions.rs` is each point's own stop (Mode Width, Stop At
  Edge off). A point between two polygons goes the shorter way (CSE-02).
  The arrow: `tool_card.rs`, `SelectionNormal`.
- Our own choices: points at the end of an edge always merge (CSE-06), and
  a falloff's shape is held where the hold starts (CSE-11).
- Left out: a closed loop round one polygon and Mitering's added edges, see
  `docs/questions/edge-chamfer-stop.md`.
- Tests: `tests/edge_chamfer_stop.rs`,
  `edge_chamfer_points_out_and_a_pull_outward_enlarges`. Two tests in
  `edge_bevel_options.rs` and one in `edge_bevel.rs` expected the refusal.
