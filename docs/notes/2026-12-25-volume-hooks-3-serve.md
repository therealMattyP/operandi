## What's new

- Kits can hand a volume straight to the viewport without waiting for the
  file: `operandi.serve_volume(...)`, or `write_vdb(..., serve=True)` to
  write and serve at once; `operandi.forget_volume(path)` lets go of it.

## Build log

- Served volumes (volume plan stage 1, hook 3; branch volume-hooks-3-serve).
  `scene_items/volume_memory.rs` keeps a generation per path, so the cache
  drops a served path at once; at most 64 served paths per kit, oldest
  forgotten first; a kit that is turned off forgets all of its paths
  (`kits/kit_commands.rs`). Tests: served bricks equal the written file's
  (`tests_volume.rs`), `serving_a_shown_path_again_shows_its_new_voxels_at_once`,
  the kit-off test in `kit_commands_tests.rs`. Float grids only; vec3 grids
  are written but not served.
