## What's new

- **A hidden mesh shows while it's selected** in **Vertices**, **Edges**,
  **Polygons** and **Materials** mode, so you can keep editing it. In
  **Items** mode it stays hidden.

## Build log

- Issue #2764, measured behaviour. `scene_items/hidden_selected.rs` decides
  what the views draw (`shown_in_view`), what clicks reach
  (`shown_to_pick`) and what tools may change (`shows_to_edit`).
  `Item::visible` and `Scene::shows` are untouched, so renders and exports
  follow the eye as before. Tests: `hidden_selected.rs`,
  `a_selected_hidden_mesh_picks_and_lassos_in_component_modes`.
- Tools that add new shapes still refuse a hidden mesh (HSM-Q04, not
  measured). Open questions:
  `docs/questions/hidden-selected-meshes.md`. Not hand-checked.
