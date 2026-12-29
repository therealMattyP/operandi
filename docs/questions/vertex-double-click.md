# Double-clicking a point in Vertices mode

The second click completes every piece that has a selected point after the
first click (DCL-01, 03, 07 to 12; `viewport/vertex_connected_click.rs`).

- **VDC-Q01 (answered 2026-12-29, DCL v1).** A plain double-click drops what
  was selected on other pieces; undo goes back in two steps.
- **VDC-Q02 (answered 2026-12-29, DCL-03).** Shift+double-click completes
  every piece with a selected point, not only the clicked one. Not tried on
  a point that was already selected; ours does the same there.
- **VDC-Q03 (open).** Ctrl+double-click on a selected point deselects
  everything (DCL-06, one try with two whole pieces selected). Not certain:
  whether the piece that wasn't clicked always goes, also when only part of
  it is selected. On an unselected point ours changes nothing.
- **VDC-Q04 (answered 2026-12-29, DCL v1).** One point right behind another
  piece's point: Wireframe takes both pieces, shaded views the front one.
- **VDC-Q05 (answered 2026-12-29, DCL v1).** With Move on, a double-click
  selects nothing.
