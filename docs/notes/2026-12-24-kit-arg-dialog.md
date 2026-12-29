## What's new

- **A kit command can ask for its values.** Run one from a menu or a key
  without an argument it needs, and a dialog asks for it, starting at the
  values you used last. Before, it was refused.

## Build log

- Kit platform design step 2, section 2.2 (UIC-80, UIC-95, UIC-98): a
  command with typed `[[command.arg]]` rows whose required argument is
  missing opens a dialog (`operandi-app/src/kits/kit_command_dialog.rs`).
  Scripts, nested kit commands and the MCP bridge are refused as before.
  Bare `args` lists of `[[python.command]]` never open one.
