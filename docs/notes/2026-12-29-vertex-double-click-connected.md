## What's new

- **Double-click a point** in Vertices mode to select every point connected to it.
  With **Shift**, every piece that has a selected point is completed. With **Ctrl** on a selected point, everything is deselected.

## Build log

- Vertices mode never had a double-click; Edges and Polygons did (Jason,
  2026-12-29, branch vertex-double-click-connected).
  `viewport/vertex_connected_click.rs` runs Select Connected on the second
  press. Tests: `vertex_connected_click_tests.rs`. Plain is DCL-01, Shift
  DCL-03, Ctrl DCL-06 (one try by hand, docs/questions/vertex-double-click.md).
  Not hand-checked (PS-06e).
