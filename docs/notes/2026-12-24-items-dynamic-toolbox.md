## What's new

- The **Dynamic Toolbox** (**Ctrl+`**) now has tools in **Items** mode: add
  a mesh, locator, camera or light, draw primitives, duplicate, set the
  center and pivot, align, match, parent, freeze, reset and merge.
- Its primitives are the usual ones you drag out, but each shape you draw
  becomes **a new item** instead of joining the selected mesh.

## Build log

- Items group of the Dynamic Toolbox (the maintainer, 2026-12-24, branch
  items-dynamic-toolbox): form `toolbox.items`, linked by `toolbox.dynamic`
  and by new Dynamic Toolboxes (`form_editor_dynamic.rs` `MODES`). A
  Dynamic Toolbox someone already changed keeps its own Items group.
- `operandi.primitive.newItem shape:` (`primitives/new_item_primitive.rs`)
  picks the ordinary primitive tool on a new mesh named after the shape,
  with PNM-D1's rules: "New Mesh" is its own undo step, and goes when
  nothing is drawn. Another tool picked before drawing goes back to the
  mesh that was selected (`without_empty_new_item`). Tests: `primitive_new_item.rs`,
  `new_item_primitives_tests.rs`. Not hand-checked.
- The Locator button uses the Items list's locator icon; no new icons.
