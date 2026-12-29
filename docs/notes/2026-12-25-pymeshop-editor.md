## What's new

- The **Python Mesh Op** script editor numbers its lines, colours the
  script and marks the line an error stopped on.
- A **Log** under the editor keeps what each run printed and the errors
  it stopped with, with **Go to Line** and **Clear Log**.

## Build log

- Run log per op in core (`meshops/meshop_python_log.rs`), filled by the
  stack runtime when it keeps an evaluation (`State::keep` in
  `mesh_stack.rs`), so it fills with Properties closed; a failed run's
  printed text rides on its error (`PRINTED_BEFORE`). Editor widget
  `controls/code_editor.rs` (own tokenizer, gutter from the galley rows),
  Log section `items/python_meshop_log_ui.rs`; `pymeshop_get` gives
  `error_line` and `log`. Tests: `meshop_python_log` unit tests,
  `code_editor` tests, `each_run_is_logged_...` in operandi-python. GUI
  steps under "Script editor" in `docs/qa/PYTHON_MESHOP_GUI_QA.md` not
  hand-checked. The Python Expression window (branch pyexpress) can use
  the same widget once that lands.
