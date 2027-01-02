## What's new

- **Falloffs** can be set from a script: `tool.attr falloff.linear start {0 1 0}`
  says where a Linear falloff starts, and `end`, `shape`, `symmetric` and
  `autoSize` work the same way.

## Build log

- `tool.attr falloff.<type or number> <setting> <value|?>` for every falloff
  type (GitHub #3220), through the falloff's own Tool Properties rows, so
  limits, greying, undo and the live tool match the panel.
  `deformers/falloff_settings_command.rs`, tests in
  `falloff_settings_command_tests.rs`. Names are Operandi's own (FSC-Q01).
  Not built: writing falloff drags into the Command History as these lines.
