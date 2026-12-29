## What's new

- **Straight view at the start**: Operandi opens with the 3D view at its
  normal angle and zoom, not tilted the way you last left it. **File > New**
  does the same. Your layout, and which views show Top, Front and so on,
  still come back.

## Build log

- Launch and new scenes put every 3D view at the default look for its type
  (the maintainer, 2026-12-28; departs from UIC-195, where a layout's
  cameras also came back after a restart). `view/view_home.rs` `at_home`,
  `layouts.rs` `views_open_at_home`. Switching layouts in one session still
  brings each back as left (UIC-198). Opening a scene file is unchanged:
  files don't store the view. Tests: `view_home_tests.rs`. Not hand-checked.
