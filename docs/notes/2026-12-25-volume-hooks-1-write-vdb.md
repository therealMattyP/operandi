## What's new

- Kits and scripts can write OpenVDB files from Python:
  `operandi.write_vdb(path, dims, origin, voxel_size, grids)` takes float or
  vec3 grids from numpy arrays, `array('f')` or bytes.

## Build log

- `operandi.write_vdb` (volume plan stage 1, hook 1; branch
  volume-hooks-1-write-vdb). Core: `scene_items/volume_write.rs`
  (checks, at most 256³ voxels, temp file then rename) and
  `kits/kit_write_folders.rs` (a kit writes only inside its `[permissions]`
  folders). Python: `operandi-python/src/volume_hooks.rs`, `operandi.py`.
  Tests: `tests_volume.rs` (round trip through vdb-rs, refusals),
  `kit_write_folders` unit tests. Scripts outside a kit may write anywhere
  (provisional).
