## What's new

- **Work Plane Settings** opens as a panel inside the window, like Snapping,
  with a circle at the top right to pin it. A pinned panel comes back the
  next time you start Operandi.
- **Work Plane Opacity** is now the last row of that panel and always in
  view. It used to be below the bottom edge of the old window.

## Build log

- Work Plane Settings moved from its own OS window to the Snapping popover's
  frame (UIC-62/64/181/185/187; branch work-plane-popover, Jason 2026-12-25).
  `window_layout/work_plane_popover.rs`; the pinned place is saved in
  `work-plane-popover.json`. Tests: `work_plane_popover_tests.rs`.
  The opacity setting itself is unchanged (`workplane_opacity`, default 25%).
  Not hand-checked on a Mac.
