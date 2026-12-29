## What's new

- Image sequences: **Load Sequence…** in the Images list adds numbered
  picture files as one moving image, for materials, Backdrops and camera
  backgrounds. It follows the timeline in the 3D view and in renders, with
  settings for first and last frame, speed, start and what happens at the end.

## Build log

- `SceneImage::sequence` (branch image-sequences; spec
  image-sequences-2026-12-24, IMS-01..18, 20..23). `render/image_sequence.rs`:
  posing writes the file for the current time into the image's `path`, so
  renderers need no changes; the frame rule is `ImageSequence::number_at` and
  `file_at`. A sequence with nothing to show drops out of
  `Scene::shading_tree`.
- Commands `operandi.clip.addSequence`, `operandi.clip.sequence`; `clip.reload`
  looks for files again. Rows in `materials/image_sequence_ui.rs`.
- Left out: Frame Hold Type User (IMS-19), keys on the settings (IMS-10),
  Replace as Sequence and Instance Sequence (IMS-24..26), LXO files
  (IMS-27..31; the LXO import has no image layers yet). Questions:
  `docs/questions/image-sequences.md`.
- Tests: `image_sequence_tests.rs` (the spec's frame lists),
  `image_sequence_ui_tests.rs`. Not hand-checked.
