## What's new

- In a dialog, one **Return** now takes the number or name you are typing and presses **OK**. It used to need two. Text the field can't read keeps the dialog open.

## Build log

- UIC-85 changed by the maintainer, 2026-12-26 (branch dialog-one-return); this is also what WP-37 measured, so the difference noted for the work plane dialogs is gone. `window_layout/form/dialog.rs` `show`: Return commits the field and OK follows on the next frame, so whoever owns the dialog can still refuse the value (`block_ok`).
- Tests: `while_typing_one_return_takes_the_field_and_is_ok`, `one_return_respects_a_block_on_the_typed_value`, `a_bad_number_keeps_the_dialog_open_with_its_text`. Not hand-checked on a Mac.
