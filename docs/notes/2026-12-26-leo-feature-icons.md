## What's new

- **Dynamics Solver**, **Dynamics Constraint**, **Dynamics Force**,
  **Particle Emitter**, **Particles**, **Whitewater** and **Smoke Domain**
  have their own icons in the item lists, instead of a cube or the mesh icon.
- The **Ocean**, **Screw**, **Cable Geometry** and **Cable Sim** steps in the
  Mesh Stack have their own icons too.

## Build log

- 18 studio icons picked by the maintainer (branch leo-feature-icons).
  `render/item_icons.rs` `physics_icon`, `items/mesh_stack_ui.rs` `op_icon`.
  Tests: `physics_items_show_their_own_icons`,
  `add_whitewater_gives_the_new_item_its_tab`.
- Seven of them have no feature on main yet, so nothing draws them until
  these land: Array Generator, Point Transform and Point Shade (#2383),
  Propagate Item and Replace with Instance (#1952), Grow Strands (#2494),
  Shallow Water (#2495).
- Still borrowed: Particle Surface (mesh) and Cable Grow (curve).
