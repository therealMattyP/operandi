## What's new

- **Mesh Stack** steps have the tools' chain button on their **X**, **Y** and
  **Z** values, so you can change **Size**, **Segments**, **Position** and the
  like together. Step falloffs have it too.

## Build log

- #3135: the UIC-56/57 link on step forms. `items/mesh_op_links.rs` finds the
  X/Y/Z (or X/Y) rows by label and spreads an edit; `mesh_stack_ui.rs`
  `number_field_row` draws them; the value strip follows the same link.
  Tests: `items/mesh_op_links_tests.rs`. No saved data. Selection rules
  (Select by ...) and U/V pairs have no link yet. Clicked through in a cloud
  build (Linux); not hand-checked on a Mac.
