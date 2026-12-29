## What's new

- **Kits:** a kit that runs in its own process (kit API 4) can now also add
  commands, menu entries, panels, views, importers, renderers and materials
  from the same `kit.toml`. They stay when the kit's process stops.

## Build log

- One kit file (kit platform design 1.2, KP-Q3): `KitManifest::with_parts`
  reads the shared tables of an API 4 manifest with the API 1-3 checks;
  `EntryPoint::None` is a kit with nothing to run. An API 4 kit counts as on
  only through `KitState::approved`, never through `kits.toml`. The
  published kits check shows no difference. Tests: `one_kit_file_...` and
  neighbours in `kit_worker_package/tests.rs`,
  `an_api_4_kits_parts_outlive_its_failed_worker` in `kit_manager_tests.rs`.
  Not built yet: `[[command]] callback`, `[[tool]]`, approval that lasts
  past the session. Not hand-checked.
