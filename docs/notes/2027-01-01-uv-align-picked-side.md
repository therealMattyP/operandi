## What's new

- In the UV view, **Quick Align** and the other island tools move only the island whose edge you picked, not the one across the seam.

## Build log

- UV island commands use the picked side of a seam edge (#3181, branch
  uv-align-picked-side): `uv/uv_ops.rs` `selected_faces` (the bug fixer's
  change, #3183) and `reference_segment`, so Quick Align turns an island by
  the edge picked on it. A lasso around both sides of a seam keeps no side
  (`uv_view.rs` `remember_lasso_sides`), so both islands count; before, only
  the first did. Tests: `island_commands_keep_to_the_picked_side_of_a_seam`,
  `quick_align_ignores_an_edge_picked_on_the_next_island`,
  `a_lasso_around_both_sides_of_a_seam_aligns_both_islands`. Not
  hand-checked.
