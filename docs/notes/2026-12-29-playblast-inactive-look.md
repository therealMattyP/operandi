## What's new

- **Playblasts** record every mesh in the view's shading, not just the
  selected ones. If you chose a look for the unselected meshes yourself,
  they record in that.

## Build log

- Playblast look (Jason 2026-12-29, branch playblast-inactive-look, on
  #2827): new views draw inactive meshes in Wireframe, and playblasts
  picked that up. While one records, `Settings::recording_one_look` (never
  saved) makes `group` return the active look (`anim/playblast_look.rs`).
  "Chosen" means a changed inactive Shading Style or a preset the user
  saved with the inactive meshes in it. Picking Wireframe when the preset
  already has it can't be told from leaving it.
- Tests: `playblast_look_tests.rs`. Not hand-checked.
