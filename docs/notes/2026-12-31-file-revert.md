## What's new

- **File > Revert** goes back to the last saved version of your scene. It
  asks first when changes or undo steps would be lost.

## Build log

- Revert (`operandi.scene.revert`, branch file-revert). `files/scene_revert.rs`
  reads the file and asks; `scenes.rs` `replace_active_scene` swaps the tab's
  whole scene state, so painted pixels, the recovery copy and panel state go
  too and the views stay. The bridge's `scene_revert` and its reread in
  `scene_load` now use the same path. Tests: `files/scene_revert_tests.rs`.
