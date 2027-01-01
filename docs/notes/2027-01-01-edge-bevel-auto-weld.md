## What's new

- **Edge Bevel** has an **Auto Weld** option: the bevel stops where its new
  points meet and joins them, so you can drag a bevel fully closed without
  it folding over itself.

## Build log

- Edge Bevel Auto Weld (the maintainer, 2026-12-31), off by default, in the
  panel and as `tool.attr edge.bevel autoWeld`. The reference has no such
  option on Edge Bevel, so the rule is ours, carried over from Polygon
  Bevel's Auto Weld (BAW-01) and Edge Chamfer's Stop At Edge (CSE-04..06):
  one width for the whole selection, typed Inset kept.
  `edges/edge_bevel_hold.rs` finds the width, `edge_bevel_flat.rs` takes out
  polygons left without area, `join_met` in `edge_bevel_junctions.rs` joins.
  Tests: `edge_bevel_auto_weld.rs` and
  `edge_bevel_auto_weld_script_attribute`. Not built: the same option
  on the Edge Bevel Mesh Stack step. Not hand-checked.
