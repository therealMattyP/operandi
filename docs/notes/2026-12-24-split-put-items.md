## Build log

- Split only: `Editor::put_prepared` (item_put.rs, 160 lines) is now
  `entry_item`, `fill_item`, `copy_meshes` and `make_instances`. No behaviour
  change; it comes off the function-size allowlist.
