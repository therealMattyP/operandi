# `edges/`: Edge and Vertex panels (app)

The Edge tab (Add Loop, Add Point and the edge tool rows), the Vertex
panel (Weld, Create clicks, vertex commands), the Bridge panel and Delete
in the viewport. Geometry is in core's
[`edges/`](../../../operandi-core/src/edges/README.md) and
[`polygons/vertex_commands.rs`](../../../operandi-core/src/polygons/README.md).

- `edge_panel.rs`, `vertex_panel.rs`, `bridge_panel.rs`.
- `edge_subdivide_ui.rs`: Edge Subdivide's options dialog.
- `quads_ui.rs`: the Grow Quads and Fill Quads dialogs.
- Tests: `edge_tab_tests.rs`, `vertex_panel_tests.rs`,
  `edge_loop_delete_tests.rs`. Geometry oracles live in core's tests; the
  app tests check routing (panel, shortcut, click, command).
