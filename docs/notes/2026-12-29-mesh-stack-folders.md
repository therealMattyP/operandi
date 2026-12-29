## What's new

- **Add Operator** has tidier folders: one **UV** folder instead of two,
  **Curves** inside **Create**, and **Deformers** as a top folder of its own.
  **Edges to Curves** is under **Edge** and **UV Transform** under **Deform**.
- In the **Mesh Stack** list, a step you opened stays open when you add its
  first falloff or selection, and the **Selection**, **Effector** and
  **Falloffs** rows fold with their own arrows.

## Build log

- Add Operator's folders follow the Add browser spec (AB-01, AB-40, AB §5).
  Two op tables split folders with `›` and ` / `, which the catalog reads as
  names. `mesh_stack_ui.rs` `operator_catalog`; `splat_stack::takes_op` still
  takes UV Transform. Tests: `ab_5_add_operator_files_ops_in_the_mesh_operations_tree`,
  `add_operator_folder_names_are_clean`.
- Group rows are plain labels (MOL-04) with an arrow when filled (UIC-35);
  a step's open state is stored as open or closed (`StackInputs::op_open`).
  Tests: `a_first_falloff_keeps_its_step_open_and_gives_the_group_an_arrow`,
  `the_mesh_ops_list_shows_mesh_operator_and_effector_rows`.
  Clicked through in the Linux app; not hand-checked on the Mac.
