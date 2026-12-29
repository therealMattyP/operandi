## What's new

- **Kit panels** give a command's choice and percentage arguments the right
  value: the chosen name, and 50 % as 50 %.
- **Kits** can put a panel's popover in their menu; that line used to stop
  the whole kit from loading.
- **Scripts:** a refused `operandi.select` no longer leaves Operandi "in the
  middle of a mouse drag", `edge.addPoint` and `edge.addLoop` work in the
  app, and `operandi.put_items` keeps a camera's Rotation Order.

## Build log

- Five reports from the keKit port (branch kit-script-bugs). Tests:
  `kits/kit_script_fixes_tests.rs`, `a_menu_can_name_a_command_only_the_app_has`,
  `put_items_keeps_the_rotation_order_it_isnt_given`.
- `script_host::call` stages every changing call, as the bridge's tools do.
- The app's own commands are listed in core,
  `command_registry/window_commands.rs`; a new one adds a line there.
- `put_items(rotation=)` on an existing item reads the angles in that item's
  Rotation Order; it used to set XYZ. `rotation_order` sets one. No published
  kit gives a rotation to an existing item.
- Panel values are converted only for typed arguments. `[[python.command]]`
  arguments have no type and get what they always got: published kits read
  choices by index and percentages as shown.
- Left as it is: `python_run` over the bridge runs without the window on
  purpose (PY-Q03); `app_command` reaches the rest.
