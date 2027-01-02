## What's new

- **Pick a picture right on an image node** in a material graph: click its
  file name, or **Choose…** on a new one, and choose a file. **Browse…** in
  the panel on the right does the same. The 3D view and renders follow.

## Build log

- Material graphs in the Schematic, step S5 (#2728).
  `rigging/material_picture.rs`; the field is `CellKind::File`
  (`node_canvas/value_cell.rs`). Tests: `material_picture_tests.rs`.
- Core: `OwnValue::file` says an input names a file; its port type is only
  text. Nothing new is saved and no command changes.
- The picked file goes through the project's copy setting, as an Image Map's
  does. Its colour space stays the node's own.
- Tried in the app by Sylvain (Mac).
