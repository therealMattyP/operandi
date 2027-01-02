## What's new

- A picture in a **kit's panel** shows under the panel's buttons, and
  scrolls with them.
- The **preview mesh** of an item a kit draws stays in the 3D view when the
  item isn't selected, also in the **Performance** and **Quality** views.

## Build log

- #3205: the form panel takes all the room there is, so a `[[panel.image]]`
  drawn after it was below the window. It now draws inside the panel's scroll
  area (`window_layout/form/panel.rs` `show_with_end`, `kits/kit_ui.rs`).
  Test: `a_panel_picture_shows_under_the_buttons`.
- #3206: a preview mesh drew with the inactive meshes' look. Performance and
  Quality draw those as wires, and a preview has no wire. It takes the active
  look when only that one shades (`kits/kit_item_draw/view.rs`). A view whose
  active style is Wireframe still shows no preview. Test:
  `an_unselected_preview_mesh_shades_where_inactive_meshes_are_wires`.
