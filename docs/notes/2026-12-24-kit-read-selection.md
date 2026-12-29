## What's new

- **Python scripts and kits** can read what is selected:
  `operandi.selection()` gives the mode, the items and each mesh's
  vertices, edges and polygons.
- **A kit's command can answer.** With `answers = true` in its `kit.toml`,
  a script that runs the command gets the returned value back.

## Build log

- Kit platform design step 2 (sections 2.1 and 2.5). New query
  `operandi.selection.query` (`command_registry/selection_query.rs`), so the
  command line and the MCP bridge read the same thing. Tests:
  `selection_query.rs`, `a_script_reads_the_selection`.
- `[[python.command]] answers` (`kit_manifest.rs`): the host replies "call
  this kit function" (`Reply::Kit`) and operandi.py calls it in place.
  Existing commands keep dropping what they return, because a released kit
  returns values nobody expects. Tests:
  `a_script_gets_a_kit_commands_answer_back`,
  `only_a_command_that_says_it_answers_is_called_in_place`.
- Not built: answers to the MCP bridge's `app_command` (it still gets the
  status line), and headless kits (step 1 of the design).
