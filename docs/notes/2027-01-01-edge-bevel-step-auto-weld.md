## What's new

- The **Edge Bevel** step in the Mesh Stack has **Auto Weld** too: the bevel
  stops where its points meet and joins them.

## Build log

- Edge Bevel step Auto Weld (the maintainer, 2026-12-31), off by default: the
  tool's option on `EdgeBevelOp`, `meshops/mesh_stack_tools.rs`. Saved only
  when on (`edge_bevel_step_auto_weld.feature`). Tests:
  `edge_bevel_auto_weld_closes_the_box`,
  `scenes_without_the_new_settings_save_as_before`. Not hand-checked.
