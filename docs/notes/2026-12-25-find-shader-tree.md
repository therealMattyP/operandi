## What's new

- **Find** (Cmd+F, Ctrl+F on Windows and Linux) now finds everything in the
  Shader Tree: groups, textures, images, shaders, render outputs, node graphs,
  environments and the Library. Each row says which group it is in. Pick one
  and the Shader Tree comes to the front, opens the closed groups and scrolls
  to it.

## Build log

- Find's Shader Tree section and tab (UIC-333, branch find-shader-tree, Jason
  2026-12-25): `find_window/search.rs` `shader_rows` lists the rows, closed
  ones too; lights are left to Scene. `materials/shader_tree_frame.rs`
  `pick_shader_row` selects a row as a click does and `reveal_row` shows it,
  which also makes Frame Selection open the Library and Render sections and
  clear a Filter that hides the layer. A picked item now brings the Items list
  to the front of its tabs too. Tests: `find_window/tests.rs`. Not hand-checked
  on a Mac.
