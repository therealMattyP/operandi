## What's new

- The **UV view** shows what the **Mesh Stack** made, at the step the 3D view
  shows, and follows every change to the stack. Clicks there select on that
  result, and both views show the same selection.

## Build log

- UV view on a Mesh Stack (#3190, MSU-01..33, branch uv-view-mesh-stack).
  `uv_view/uv_shown.rs` gives the UV view its mesh and selection from
  `Editor::active_on_stack`; `stack_select` takes the UV view's selection
  commands. Tests: `uv_view/stack_tests.rs`. Not hand-checked. On a
  stack's result the lasso takes polygons in the Rectangle style; other
  styles, edges and points wait for measuring (MSU-Q01).
