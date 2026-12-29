## What's new

- **Form Editor:** the **Command** box is as wide as the panel and grows to
  show a long command whole. So do the **Condition** box and the one under
  **+ Button…**, and **Esc** now keeps the old command.

## Build log

- #2777: `controls/field_edit.rs` `add_command_line` (a wrapping one-line
  box), used by `form_editor.rs` `form_command_field` and `command_draft`,
  the pie slots and Add Button's pop-up. Esc follows UIC-51. Tests:
  `the_command_box_shows_a_long_command_whole`,
  `the_add_button_box_grows_with_a_long_command`. Not hand-checked.
