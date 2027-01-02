## What's new

- A renderer kit can show only the settings that matter for what you picked,
  such as those of one look among several, and hide the rest.

## Build log

- `shown_by` on a kit renderer's setting or button, written like
  `enabled_by` (branch renderer-kit-shown-by). While it isn't met the row
  isn't drawn; a section or tab without rows isn't either. Values stay in the
  scene and in the snapshot. Departs from UIC-92 and UIC-117 only where a kit
  asks for it.
- `renderer_setting.rs`: `shown_sections`, `shown_tabs`. A rule counts only
  when it names a setting listed before it, at a value that setting can have,
  so nothing is hidden for good. The Render item and Viewport Properties both
  draw from these.
- No scene file change. Older versions pass over the hint and show the row.
- Tests: `kit_renderer_setting_hints.rs` (core),
  `renderer_settings_ui_tests.rs` (app).
