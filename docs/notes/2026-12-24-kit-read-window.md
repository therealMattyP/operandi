## What's new

- **Python scripts and kits** can read what the window knows: the 3D
  views, what is under the pointer, snapping, and whether a command can
  run now.

## Build log

- Kit platform design step 2, section 2.1. New app queries in
  `commands/window_query.rs`, answered beside `operandi.view.camera`.
  `operandi.command.state` gives what a button running the line shows
  (`Operandi::line_state`). Tests: `window_query_tests.rs`.
- Not built yet: reading a preference or the current layout.
