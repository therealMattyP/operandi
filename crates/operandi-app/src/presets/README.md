# `presets/`: preset browser, libraries and value presets (app)

The preset browser (its own OS window, thumbnails, drag and drop onto
meshes), online libraries (preferences and downloads), the Add browser,
the profile library for Bevel's Content Browse, project presets, tool
presets in the app, and value presets on number fields. Core's
[`preset/`](../../../operandi-core/src/preset/README.md) holds the
windowless half.

## Start here

- `preset_browser.rs`, `preset_browser_ui.rs`: the browser's state and
  drawing.
- `preset_browser_ui/folders.rs`: the Folder Tiles layout (folder tiles,
  "(parent)", the path drop-down, the layout toggle and
  `operandi.pbview.layout`).
- `preset_thumbs.rs`: thumbnails (rendered from preview scenes).
- `preset_ui.rs`: presets stage 0 (File menu, right-click routes).
- `online_library.rs`, `online_library_ui.rs`: online libraries. Downloads
  run on background threads with curl.
- `add_browser.rs`: one widget for every "add something" list.
- `profile_browser.rs`, `profile_library.rs`, `project_presets.rs`,
  `value_presets.rs`.
- `tool_presets_panel.rs`, `tool_presets_form.rs`: the Tool Presets panel
  (list, Start / Duplicate / Delete, and the form of a preset's rows). The
  user's rows live in core's `tools/tool_preset_user.rs` and are written to
  `tool-presets.toml` in the user data folder.

## Testing

`preset_browser_tests.rs`, `preset_drop_tests.rs`, `preset_ui_tests.rs`,
`online_library_tests.rs` (with a fake network), `tool_presets_tests.rs`,
`tool_presets_panel_tests.rs`,
and the reference content folder tests.

## Gotchas

- Online libraries are off by default and use a fake network in tests.
  Never let a test reach the real internet.
