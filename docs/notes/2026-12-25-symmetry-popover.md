## What's new

- **Symmetry**'s options open as a panel, like Snapping and Work Plane
  Settings, with a circle at the top right to pin it. Option-click or
  right-click the **Symmetry** button to open it. A pinned panel comes back
  the next time you start Operandi.

## Build log

- Symmetry's options moved from a drop-down menu to the Snapping popover's
  frame (UIC-62/64/181/185/187; branch symmetry-popover, Jason 2026-12-25).
  The Axis choices are now one dropdown (UIC-113). The commands are the same.
- Opening, pinning and the saved place are shared with Work Plane Settings in
  `window_layout/option_popovers.rs`; the rows are in `symmetry_popover.rs`
  and `work_plane_popover.rs`. The pinned place is saved in
  `symmetry-popover.json`. Tests: `option_popovers_tests.rs`.
  Clicked through on Linux; not hand-checked on a Mac.
