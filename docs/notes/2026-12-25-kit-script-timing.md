## What's new

- **Redo** after a kit command or script brings back every item it selected,
  not only the ones selected when it made its last change.
- **AI connection:** a script sent just as the one before it ends waits its
  turn; now and then it was refused with "A script is already running".

## Build log

- keKit findings 27 and 29 (branch kit-script-timing). Selecting items is no
  undo step, so `command_exec::keep_last_selection` puts the last selection
  in the folded step. Undo is as it was.
- `app_command` with an `operandi.python.run` line waits up to a minute
  (`Wait::ScriptTurn`), as `python_run` does. Not new: train dec25-b
  itself (f87a321e2) does it too. A script's end reaches the app on its next
  frame; the refusal hit lines sent in between.
- Tests: `a_folded_step_redoes_the_items_selected_after_its_last_edit`,
  `kits/kit_script_fixes_tests.rs`.
