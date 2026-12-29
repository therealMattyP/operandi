## What's new

- **Grow Strands** combs long hair on fine meshes in a fraction of a second
  instead of many seconds, and very long strands hang straight to their tips.
- **Ride On** starts simulating several times sooner on detailed surfaces.
- **Strand Tubes** follows smooth curves as they draw and closes round
  closed lines without a gap.
- **Import**, presets and pasted items keep every link between physics items
  (solver, bodies, Ride On, emitters, forces, rules).

## Build log

- Follow-ups to the review of #2494, #2602 and #2614.
- Combing: `meshop_strand_surface.rs` `NearSurface` uses the box tree of
  `background_constraint.rs` (new `nearest_triangle`) in place of a grid of
  cubes, which also missed surfaces past 24 cubes and big polygons.
- Ride On: `physics_cloth_surface.rs` binds the pins through the same tree
  and reads only the triangles they ride on each frame. The surface is read
  without the simulation shown now (`physics_shown::clear`); before, riding
  on a simulated surface depended on the frame shown.
- Links: new `physics/physics_links.rs`, called where Mesh Stack links are
  carried over.
- Tubes: `meshop_strand_tubes.rs` `drawn_strand` samples curves for tubes
  and for Cycles (`strand_export.rs`), so both draw the same line.
- `strand_volume.rs`: the rest mass is summed in key order. No test: the
  difference was in the last digits before rounding, too small to provoke.
- Tests: `long_strands_on_a_fine_surface_hang_down_to_the_tip`,
  `a_big_polygon_among_small_ones_is_found_from_anywhere_near_it`,
  `a_closed_lines_tube_has_no_gap`,
  `a_curves_tube_follows_the_curve_not_its_control_points`,
  `physics_settings_keep_their_links_after_import`,
  `a_track_on_a_simulated_surface_ignores_the_frame_shown`.
- Not tried by hand in the app.
