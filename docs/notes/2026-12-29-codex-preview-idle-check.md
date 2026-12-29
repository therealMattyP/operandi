## What's new

- **Preview** picks up the last edit even when the picture has finished and you stop moving the pointer.

## Build log

- Schedule a follow-up scene check in `render/preview_ui.rs` when the editor revision changes between checks. Covered by `a_throttled_edit_gets_another_scene_check_when_idle`. Checked six edits in a Preview window with no further input between each edit and the new picture.
