## What's new

- Drag the bottom-right corner of the **Add Item**, **Add Mesh Operation** and other Add windows to resize them. Each opens at its last size, also after a restart.

## Build log

- The Add browser resizes by its bottom-right corner, 250 x 150 at the
  smallest (AB-10, #3187, branch add-window-resize): `presets/add_browser.rs`
  `resize_corner`. Its top-left stays put, also where it opened left of its
  button; Esc puts the old size back. A short one drops its bottom bar, then
  its navigation bar, so the search and lists still fit (our choice). Sizes
  are kept by title with the toolboxes' in `popover-sizes.json`
  (`window_layout/popover_size.rs`, which now shares `corner_grip`). Tests:
  `popover_size_tests.rs` `add_browsers`.
