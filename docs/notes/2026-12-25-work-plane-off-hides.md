## What's new

- The **Work Plane** button is a plain on/off now. On adds the work plane's
  grid; off (or **End**, or **Reset Work Plane**) removes it. Before, the grid
  stayed on screen after you turned the work plane off.
- The ground grid no longer disappears while the work plane is on. Only
  **Show Grid** in **Viewport Properties** hides it.
- **Work Plane Opacity** starts at 50% instead of 25%. A value you picked
  yourself is kept.

## Build log

- Jason, 2026-12-25: off = ground grid only, on = work plane grid added. Each
  view's Show Work Plane now defaults to Active and Show Grid to Always
  (Show Grid departs from the measured default, on Jason's word). The old
  defaults in saved views load as the new ones (`view_display.rs`).
- Turning the work plane off also sets Show Work Plane Always back to Active in
  every view. **Numpad \*** still shows the automatic plane's grid until then.
- Display preferences are version 3: a saved opacity of 25 becomes 50 and Show
  Work Plane is turned on once, because saving any display setting wrote the
  old defaults too.
- Tests: `saved_views_leave_the_old_grid_defaults_behind`,
  `the_button_shows_the_plane_when_on_and_hides_it_when_off`,
  `the_old_saved_work_plane_opacity_moves_to_the_new_default`.
