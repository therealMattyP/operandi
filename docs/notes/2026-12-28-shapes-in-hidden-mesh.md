## What's new

- The **Cube** tool, a unit cube and **Pen** now add to a selected mesh even
  when its eye is off. In **Items** mode the mesh stays hidden.

## Build log

- Issue #2764, measured behaviour, built on #2798. `Scene::shows_to_add`
  (`scene_items/hidden_selected.rs`) says which hidden mesh takes a new
  shape. What isn't measured still refuses: HSM-Q04 in
  `docs/questions/hidden-selected-meshes.md`. Tests:
  `the_cube_unit_cube_and_pen_add_to_it`,
  `what_was_not_measured_still_refuses_new_shapes`.
