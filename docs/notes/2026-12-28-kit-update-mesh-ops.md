## What's new

- **Kits**: after you install a new version of a kit that's on, its mesh
  operations have their new settings right away. Before, they came only after
  a restart. Operations already in your scene keep their values.

## Build log

- An updated kit's `[[meshop]]` types replace the ones its earlier version
  registered (branch kit-update-mesh-ops). `kits/kit_meshop.rs`
  `register_kit_ops`, `meshops/meshop_types.rs` `replace_kit_types`; steps in
  an open scene read their values again (`OpDef::outdated`, `OpKind::revived`),
  as they would after reopening the scene. Tests: `tests/kit_meshop_update.rs`,
  `installing_a_new_version_replaces_the_kits_mesh_operations`. Checked
  in the app on Linux with a small kit, before and after. Python files that a kit's main module imports still need a
  restart, as before.
