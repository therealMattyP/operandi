## What's new

- **Edge Bevel** and **Edge Chamfer** no longer leave a spike where the
  beveled edge ends at a corner that other edges run into, such as a flat or
  slightly bent side split into triangles.

## Build log

- Corners with extra edges (issue #3212, CSP-01..03, 20, 40, 44, 47, branch
  claude/edge-bevel-corner-spikes-3212). `edges/edge_bevel_junctions.rs`
  `extra_edge_crossings`, `slides_off_point`: each extra edge ends the Inset
  along itself and one polygon closes the corner. Bent tops are cleaner than
  the reference on purpose (the maintainer, 2027-01-01;
  docs/questions/edge-bevel-split-corner.md). Steep caps keep their measured
  end (EBS-07..10). Tests: `edge_bevel_split_corner`, and
  `edge_bevel_cap_edges` now expects the measured corner instead of our older
  one. Not hand-checked in the app.
