## What's new

- **Playblast** always records a 3D view. With a UV view or a kit's view
  active it records another 3D view on screen, and with none on screen it
  says so instead of recording the wrong panel.

## Build log

- A playblast picks its 3D view at the start and keeps to it; the active
  view doesn't change (#2867, branch playblast-3d-view).
  `anim/playblast_view.rs` `playblast_view`, `playblast_rects`. Tests:
  `playblast_view_tests.rs`. Not hand-checked.
