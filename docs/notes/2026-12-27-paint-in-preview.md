## What's new

- **Painting** shows in the Preview, the Cycles and Storm views, bakes and
  final renders after each brush stroke, without saving the image first. An
  image that was never saved used to come out magenta there.

## Build log

- The renderers read images from files, so unsaved paint never reached them
  (#2638, branch paint-in-preview). A render now gets a copy of the scene
  whose changed images name temporary files (`painting_ui/painted_files.rs`
  `PaintedFiles::name_in`, `with_painted_files`), and changed pixels count as
  a scene change (`preview.rs` `render_settings_differ`). Tests:
  `painted_files_tests.rs`. Not done: MCP renders without the window; a
  Photoshop image with unsaved paint renders its composite. Not hand-checked,
  and not rendered with the real Cycles library.
