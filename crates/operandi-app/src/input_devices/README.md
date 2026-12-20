# `input_devices/`: keyboard, mouse, tablet and 3D mouse (app)

Turning raw input into app actions: native events at the platform
boundary, key toggles (hold a tool's key), Q and Esc drop keys, menu
shortcut text, pen tablets (pressure, tilt), and 3D mice (SpaceMouse).

## Start here

- `input.rs`: translates native events. A complete fast drag can arrive
  within one frame, so events are coalesced carefully.
- `native.rs`: platform glue.
- `nav_pointer.rs`: the orbit, pan and zoom pointers view navigation
  shows (#1144), drawn in code and shown through the patched egui-winit.
- `key_toggles.rs`, `drop_keys.rs`: hold-to-use and the way out of any
  tool.
- `tablet.rs`: pen tablet input.
- `space_mouse/`: 3D mice (decode, motion, buttons, preferences, and the
  3DxWare driver source on macOS).
- `menu_chord_text.rs`: a menu entry's shortcut text per platform.
- `keymap.rs`: the scoped key map: each key's chord, command and scope
  (panel, modes, tool state); the most specific match wins (IM-22).
- `keymap_file.rs`: input-map.json as a diff from the factory keys.
- `key_dispatch.rs`: which commands a key press runs.

The editable input map itself (shortcuts and the Input Map editor) is in
[`settings/`](../settings/README.md) (`preferences.rs`,
`input_map_editor.rs`).

## Testing

`input_focus_tests.rs` (shortcuts vs text fields vs modals),
`key_toggles_tests.rs`, `drop_keys_tests.rs`, `mouse_rule_tests.rs`,
`nav_lock_hide_tests.rs`, `look_around_tests.rs`, `shifted_key_tests.rs`.

## Gotchas

- Shortcuts shown on buttons and tooltips come from the editable input
  map. Never hard-code a key in a label.
- Shift+symbol keys arrive as the symbol on some platforms
  (`shifted_key_tests.rs`).
- On macOS a press inside one of our windows makes Operandi the active
  app (`native.rs`, `activate_on_click`): some pen tablet drivers let the
  pen draw in our window while another app keeps the keyboard.
- Keypad digits are told apart from main-row digits by our patched
  `vendor/egui-winit`.
