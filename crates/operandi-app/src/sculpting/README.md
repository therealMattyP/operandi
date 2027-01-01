# `sculpting/`: sculpting UI (app)

The Sculpt tab, brush cursor and strokes in the view, the brush panel,
the Multiresolution section, and the Remesh and Automatic Retopology
dialogs. Core is [`sculpting/`](../../../operandi-core/src/sculpting/README.md).

- `sculpt_ui.rs`: the Sculpt tab and strokes.
- `multires_ui.rs`, `remesh_dialog.rs`.
- `sculpt_hud.rs`: the Sculpt HUD in the 3D view (UIC-336). It holds no
  settings: the buttons run the multires commands and the sliders are the
  brush's Tool Properties rows.
- Tests: `sculpt_ui_tests.rs`, `multires_ui_tests.rs`.
