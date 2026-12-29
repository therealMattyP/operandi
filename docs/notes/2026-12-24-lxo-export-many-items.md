## What's new

- Exporting a scene with tens of thousands of items to **LXO** is much
  faster: 50,000 parts in groups take under a second instead of about half
  a minute. The file is the same as before.

## Build log

- LXO export searched the whole item list once per item (branch
  lxo-export-many-items). `Scene::tree_order` and
  `item_shear::baked_into_points` now use `Scene::children_by_parent`, one
  pass over the list; `lxo/export.rs` and `export_lxo` keep parents and
  locators in sets, and `export_lxo` asks once whether there is an Instancer
  instead of once per item moved out of a group. Files compared byte for
  byte before and after on five generated scene shapes up to 50,000 parts.
  Tests: `a_mixed_up_list_is_in_tree_order`,
  `lxo_export_moves_items_out_of_groups_the_same_with_an_instancer_beside_them`;
  `more_mesh_layers_than_the_format_holds_are_refused` writes 65,536 items.
  Not measured: many leaning items with their own pivots
  (`lxo/center_pivot.rs`), scenes with an Instancer and many grouped items,
  which still take the slower way.
