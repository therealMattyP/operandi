## What's new

- **Python scripts and kits** can read what the tools work with: the open
  tool and its values, the Action Center, the work plane, Symmetry, the
  falloff's weights and what a ray hits.
- **Scripts can look commands up**: `operandi.commands()` lists them and
  `operandi.command_help(name)` gives one command's arguments.

## Build log

- Kit platform design step 2, section 2.1. New queries in
  `command_registry/state_query.rs` and `kits/command_query.rs`, so the command
  line and the MCP bridge read the same things. The Action Center's answer
  is the pivot service's own (`live_pivots`, or Move's request), not a
  second calculation. Tests: `state_query.rs`,
  `a_script_reads_the_tool_state_and_the_commands`.
- `values` holds every setting the live tools share, not only the open
  tool's: no table says which ones a tool uses.
- Not built yet: what only the window knows (snapping, views, what is
  under the pointer, whether a button is enabled), a kit's
  `[[python.command]]` names in `commands()`, and rays against a Mesh
  Stack's result.
