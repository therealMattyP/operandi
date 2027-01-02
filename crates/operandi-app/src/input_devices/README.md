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
- `mode_pointer.rs`: the crosshairs that show Vertices, Edges, Polygons
  and Materials; `pointer_art.rs` draws them and the navigation pointers.
- `key_toggles.rs`, `drop_keys.rs`: hold-to-use and the way out of any
  tool.
- `hold_keys.rs`: a tap and a hold of one key are two keys in the map.
- `tap_hold.rs`: whether a key with a hold was tapped or held, and what
  each does (tap Space for Tool Properties, hold it for the toolbox).
- `window_menu_key.rs`: Windows: keeps Alt+Space from opening the window menu.
- `space_tap.rs`: what a tap of such a key runs.
- `lasso_partial_key.rs`: 8, tapped or held, for Lasso Partial.
- `tablet.rs`: pen tablet input.
- `space_mouse/`: 3D mice (decode, motion, buttons, preferences, and the
  3DxWare driver source on macOS).
- `menu_chord_text.rs`: a menu entry's shortcut text per platform.
- `keymap.rs`: the scoped key map: each key's chord, command and scope
  (panel, modes, tool state); the most specific match wins (IM-22).
- `keymap_file.rs`: input-map.json as a diff from the factory keys.
- `new_defaults.rs`: factory keys added in an update, and the rule that
  the user's own key wins over them. Add new default keys to its list.
- `key_dispatch.rs`: which commands a key press runs.

The editable input map itself (shortcuts and the Input Map editor) is in
[`settings/`](../settings/README.md) (`preferences.rs`,
`input_map_editor.rs`).

## Testing

`input_focus_tests.rs` (shortcuts vs text fields vs modals),
`key_toggles_tests.rs`, `drop_keys_tests.rs`, `mouse_rule_tests.rs`,
`nav_lock_hide_tests.rs`, `look_around_tests.rs`, `shifted_key_tests.rs`.

`shortcut_spec_tests.rs` presses every default shortcut against the
written shortcut specs (SC-xxx, KD-xx, later rulings) in each selection
mode. A new default key must get a row there: in `SPEC` with its spec
id, or in `NO_SPEC` until it has one. `DIFFERS` lists where the app and
the spec disagree, waiting for a ruling. The real Mac menu bar is covered
by the nightly real-key test (`scripts/real-keys.py`).

`real_key_sweep_tests.rs` writes `scripts/real-keys-sweep.json`: every
`SPEC` row the Mac Key Tester can type, with the command lines a press
records. The nightly presses each one as a real key and compares. When a
shortcut changes, rewrite the list with
`OPERANDI_WRITE_REAL_KEYS=1 cargo test -p operandi-app real_key_sweep`.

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
