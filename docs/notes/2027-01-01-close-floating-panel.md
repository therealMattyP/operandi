## What's new

- **Closing a floating panel's window closes the panel.** Command History,
  Statistics, Shader Tree and the others used to dock at the right edge of the
  main window instead, often very wide. Open them again from **Window >
  Panels** or with their key (#3166).

## Build log

- A floating window's close button closes every registry panel in it, as it
  already did for the Schematic (#3166, branch close-floating-panel):
  `window_layout/panel_close.rs` `close_panels_with_window`, with
  `close_dock_pane` split out of `close_registry_panel`. Toolbox, Tool
  Properties and a side column's whole group (Items, Properties) still dock
  back, since a layout always has them (PANEL-Q08), and so does a missing panel's placeholder. This replaces
  the provisional answer under "Floating dock windows" in
  `SPECIFICATION_QUESTIONS.md`. Tests: `panel_close_tests.rs`.
