## What's new

- **Work Plane Settings** has a new order and clearer names: **Reset Work
  Plane**, **Align Work Plane to Selection**, **Rotate**, **Offset**, **Edit**
  and **Draw Axes** come first. **Grid and Work Plane Settings** opens that
  page of **Preferences**.
- One **Show Work Plane** switch instead of two: the one in each view's
  **Viewport Properties > Visibility**. The one in the Work Plane panel and in
  **Preferences > Display** is gone.
- A **Fixed** grid starts at 0.1 m squares instead of 1 m. A size you use is
  kept.
- **Viewport Fit Factor** moved to **Preferences > Display**, and the **Grid
  and Work Plane** page has two groups. **Preferred Plane** is greyed while
  its bias is 0% and it isn't locked, where it did nothing.
- **Plane and Grid Increments** has seven choices, from **10** to
  **10, 25, 50**.
- Turning **Faded Grid Color Axes** off leaves the ground's axes grey instead
  of removing them. They are grey with **Draw Faded Grid** off too, and then
  run at full strength to the view's edge.
- The ground's axis lines hide together with the ground grid (**Show Grid**).
  Before, they stayed on screen without it.

## Build log

- Grid settings spec v2, GS-10 to 13, 20 to 26 and 30 to 33; builds on
  work-plane-off-hides. `window_layout/work_plane_popover.rs`,
  `viewport/work_plane_moves.rs`, `settings/units_preferences.rs`.
- `display.workplane_display` is gone from `pref.value`; old files that hold it
  still load. Units preferences are version 3: a saved 1 m becomes 0.1 m only
  with a Dynamic grid, where the Size row was greyed.
- Reset Panel on Grid and Work Plane no longer resets Display Color Values in
  Display Space (its row is on Distance Units, which now resets it).
- Saved increments load as the same series under its new name. Powers of 2 has
  no match and becomes 10, 20, 50. The 28-point spacing is unchanged; the
  series also drives Coordinate Rounding and Walk, which weren't measured.
- Not built yet: the panel rows of part 2 (GS-40 to 45).
- Tests: `work_plane_rows_follow_the_reference_order`,
  `the_grid_settings_button_opens_the_preferences_page`,
  `the_old_saved_grid_size_moves_to_the_new_default`,
  `the_retired_app_wide_work_plane_switch_loads_and_is_dropped`,
  `fit_factor_resets_with_the_display_page`,
  `grid_increments_follow_the_measured_series`,
  `every_show_grid_and_show_work_plane_pair_draws_its_grids`,
  `ground_axes_turn_grey_instead_of_going_away`. The panel, the page
  and the grey axes were looked at in the Linux build; not checked by hand on a Mac.
