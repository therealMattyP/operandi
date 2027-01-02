## What's new

- **Use Material** can pick one of the scene's materials: click the **▾**
  beside **Material Name**. On Bevel, Edge Bevel, Edge Chamfer, Edge Extrude,
  Vertex Bevel, Vertex Extrude, the slice tools' **Material** and the Mesh
  Stack steps that name a material.

## Build log

- The ▾ name list of the dialogs (UIC-91) is now one shared piece,
  `window_layout/form/name_list.rs`, and Tool Properties words fields can
  have it (`Field::names_in_use`). Lists over 12 names get a filter
  (UIC-42), in the dialogs too. GitHub #3236. Mesh Stack rows go by
  `MATERIAL_KEYS` in `items/mesh_stack_ui.rs`. Tests:
  `tools/material_name_list_tests.rs`. Not hand-checked on a Mac.
