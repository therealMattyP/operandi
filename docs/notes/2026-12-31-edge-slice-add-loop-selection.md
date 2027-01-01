## What's new

- **Add Loop** with polygons selected cuts only those polygons, and leaves its
  new edges, points and both halves of each polygon selected.
- **Edge Slice** keeps every piece of a selected polygon selected. Before, one
  piece dropped out.

## Build log

- SAS-30, 32 (Add Loop, `slicing/add_loop_split.rs`) and SAS-40, 41, 43 (Edge
  Slice, `slice.rs` `edge_slice_cut`), branch edge-slice-add-loop-selection, on
  top of PR 3154 and the Edge Slice split. Topology Pen's Add Loop and the typed
  `edge.addLoop a: b: t:` still cut the whole ring. Tests:
  `add_loop_selection.rs`, `slice_tools.rs`. Not hand-checked. Open: LS-Q25 to
  LS-Q27 (docs/questions/loop-slice-selection.md).
