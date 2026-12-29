## What's new

- **Work Plane Settings** (Option-click the **Work Plane** button) is now a
  short list, with the shortcuts shown on the buttons.
- **Rotate**, **Offset** and **Edit Work Plane** open a small window with
  **OK** and **Cancel** instead of filling the panel.
- **Ground X/Z Axes** and **Actual Plane Badge** moved to **Viewport
  Properties > Visibility**. Each view has its own, and they are remembered.

## Build log

- Asked for by the maintainer, 2026-12-26; replaces the "keep them" part of
  GS-25. `window_layout/work_plane_popover.rs`.
- Fixed, Plane and Ground Grid are gone from the panel: turning Fixed off was
  Reset, Plane is Preferred Plane with Lock Preferred Plane, and Ground Grid
  is Show Grid.
- `Drawing::ground_axes` and `Drawing::plane_badge` replace two app-wide
  switches that were never saved. Commands `operandi.view3d.showGroundAxes`
  and `operandi.view3d.showPlaneBadge`.
- WP-35 to WP-39: `viewport/work_plane_dialogs.rs`. The bare commands
  `operandi.workPlane.rotate`, `.offset` and `.edit` open the dialogs. One
  difference from WP-37: while typing, the first Return takes the number and
  the second is OK, as in every dialog here (UIC-85).
- Rotate and Offset still start from the plane facing the view while the
  plane is automatic: `docs/questions/work-plane-panel.md`.
- Tests: `work_plane_dialogs_tests.rs`, `work_plane_rows_follow_the_reference_order`,
  `visibility_rows_edit_the_views_settings`. Not checked by hand on a Mac.
- Its buttons and checkboxes span the panel (`form::rows::wide`), now the rule
  for popovers made mostly of buttons: UIC-116, the maintainer, 2026-12-26.
- The launch tip "Keep Symmetry and Work Plane open" shows the new panel
  (`assets/tips/30-pin-panels.png`).
