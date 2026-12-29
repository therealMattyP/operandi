## What's new

- **Scripts and kits:** `operandi.export_file(..., sync=False)` writes a file
  without forcing it onto the disk first. The file still replaces the old one
  whole (never half written), but a power cut straight after may lose it. For
  many files another program reads at once, such as the LightWave Bridge's:
  in a timed send, forcing each file onto the disk took about 60% of each
  mesh's export. File > Export and `scene.saveAs` still always wait.

## Build log

- `interchange::without_disk_wait` (a per-thread switch, restored on return)
  makes `write_atomic_with` use the existing
  `operandi_files::write_atomic_unsynced_with`, as the recovery journal
  already does. `command_exec::export_notes` reads `sync: false`; it isn't a
  `scene.saveAs` argument, so the typed command and its checks are
  unchanged. USD export goes through the app's own writer and still waits.
- Measured in a test build on an empty scene with 300 generated grid meshes
  (31k polygons each), one `export_file` per mesh: 33 to 152 ms per mesh in
  the app against about 4 ms for the same export in a core test. `sample`
  showed about 60% of it in `File::sync_all` on the file and on its folder.
  Before and after numbers are in the PR.
- Tests: `an_export_without_disk_wait_writes_the_same_file_and_then_waits_again`,
  `export_file_without_sync_writes_the_same_file`.
