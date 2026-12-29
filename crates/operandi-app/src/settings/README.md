# `settings/`: Preferences, colour themes and the input map (app)

The Preferences window and everything it saves: mouse navigation, display
and selection options, units and grid, tool handles, undo and autosave,
file I/O, rendering, UI, mesh item defaults, colour themes, and the
Input Map editor. Plus `pref.value`, the one command that reads or sets
any preference.

## Start here

- `preferences.rs`: the Preferences window, navigation presets, the
  editable input map's storage.
- `prefs_commands.rs`: `pref.value <name> <value|?>`.
- `prefs_file.rs`: the one load/save path for small preference JSON files
  (size cap, parse, validity check).
- `input_map_editor.rs`: view, search and rebind shortcuts.
- `input_map_kits.rs`: the rows for the commands of the kits that are on.
- `input_map_extra_keys.rs`: extra keys per command and the Add Key
  form; `key_commands.rs`: Map Command to Key and `operandi.key.*`.
- `mouse_map.rs`: Custom mouse navigation; `mouse_actions.rs`: the 3D
  views' remappable selection and tool mouse actions (G8), translated
  into factory chords as presses arrive.
- `color_theme.rs`: user colour themes (palettes in `theme/presets.rs`).
- One file per Preferences page: `defaults_preferences.rs`,
  `selection_preferences.rs`, `units_preferences.rs`,
  `navigation_preferences.rs`, `undo_autosave.rs`, ...

## Testing

`preferences_tier1_tests.rs`, `preferences_tier2_tests.rs`,
`prefs_checkbox_tests.rs` (every checkbox shows its new state),
`history_limit_tests.rs`, `autosave_crash_tests.rs` (kills the app
mid-save).

## Gotchas

- A new preference needs a `pref.value` name so scripts and tests can set
  it (UIC-164).
- Preferences are per user, not per scene. Don't put scene data here.
- Tests must use their own data folder, never the user's real one.
