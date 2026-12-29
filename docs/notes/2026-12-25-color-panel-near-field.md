## What's new

- **Mac:** the Colors panel opens next to the panel whose color you clicked,
  not in the bottom-left corner of the screen.

## Build log

- The macOS Colors panel is placed beside the calling field's panel (right,
  else left, else under or over the field), on the field's screen; it stays
  put for other fields in the same panel (Jason 2026-12-25, UIC-58, branch
  color-panel-near-field). `controls/os_color_place.rs`,
  `os_color.rs` `open_panel`. Tests: `os_color_place::tests`. The Windows
  dialog is unchanged. Not hand-checked on a Mac.
