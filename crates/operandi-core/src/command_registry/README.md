# `command_registry/`: the table of every command (core)

One table, `COMMANDS`, lists every command Operandi accepts on the command
line, in scripts and over the MCP bridge: its name, arguments, units,
help text and class. Tests hold the table, the parser, and every button
and menu entry to each other, so a command can't exist in one place and
be missing from another.

The owner file is `../command_registry.rs` (entry types such as the row
and argument structs). The code that *runs* commands is in
[`commands/`](../commands/README.md).

## Start here

- `commands.rs`: joins the per-area sections into `COMMANDS`. The order of
  sections here is the order users see in `command.list` and help.
- `commands/<area>.rs`: the rows, one file per area (`animation.rs`,
  `items.rs`, `polygon_uv.rs`, `tool_starters.rs` ...). This is where a new
  command's row goes.
- `tool_ids.rs`: `TOOL_IDS` (the `tool.set` ids, in display order) and
  `TOOL_PHRASES` (each tool's Input Map phrase, sorted).
- `lookup.rs`: finding a row by name, by command line or by filter.
- `scene_sample.rs`, `scene_snapshot.rs`, `selection_query.rs`,
  `state_query.rs`: kit-facing commands that read
  scene data, the selection and the open tool with the settings it
  works with, as JSON.
- `tests.rs`: the table's own checks (names, examples, sorted lists).

## Adding a command

1. Add its row in the right `commands/<area>.rs`, in its section.
2. Give it a class: undoable (default), `.ui()`, `.side_effect()` or
   `.quiet()` (UIC-225).
   `every_command_in_the_table_has_a_class` fails until it has one.
3. If it renames an old command, add the rename to
   `commands/command_names.rs` (one sorted line).
4. Write the handler (core `command_exec.rs` or the app's
   `command_handlers.rs`).
5. `command_contract_tests.rs` (app) then runs it automatically and checks
   undo, redo and save/reopen agree. If it can't pass yet, add it to
   `KNOWN` there with the reason.

## Testing

`scripts/check-fast.sh command`, plus `cargo test --locked --workspace --
command_registry::`.

## Gotchas

- Names follow the reference name map so scripts port (see
  [COMMAND_NAMES.md](../../../../docs/COMMAND_NAMES.md)). Don't invent a
  name when the map has one.
- `TOOL_PHRASES` is sorted and tested; `TOOL_IDS` and `COMMANDS` are *not*
  sorted, because their order is what users see.

## See also

[COMMAND_REGISTRY.md](../../../../docs/COMMAND_REGISTRY.md).
