## What's new

- The pointer shows your selection mode: over a 3D or UV view it is a
  crosshair with a small dot, line, square or checkered patch in
  **Vertices**, **Edges**, **Polygons** and **Materials**, and the plain arrow
  in **Items**, **Center** and **Pivot**.
- The orbit, pan and zoom pointers are no longer tiny on a high-resolution
  screen in Windows and Linux.

## Build log

- Selection mode pointers (MPT-01..07, 11..15; branch mode-pointers).
  `input_devices/mode_pointer.rs` draws them, `pointer_art.rs` holds the
  drawing and the screen scales for them and the navigation pointers, and
  `viewport/view_overlays.rs` `show_mode_pointer` shows one. Navigation
  pointers win (MPT-12), and so does any pointer another control asks for.
  The vendored egui-winit's pointer requests now name their window. Tests:
  `viewport/mode_pointer_tests.rs`, `mode_pointer.rs`, `pointer_art.rs`,
  `a_custom_pointer_request_lasts_one_frame`. The tool pointer (MPT-08..10)
  isn't built (docs/questions/mode-pointers.md). Not hand-checked on macOS or
  Windows.
