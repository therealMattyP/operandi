## What's new

- **Vertex Bevel** no longer stops with an error when two selected points
  beside each other get an **Inset** as long as the edge between them.

## Build log

- #2342: at a full Inset the polygon between two selected neighbours has no
  area, and `vertex_commands.rs` `corner_cut_full` refused it; Vertex Bevel
  now keeps it, marked as meant (VX-B17). Cuts still stop at their own edge's
  end and stay separate points (VX-B12 to VX-B16, VX-B20). Vertex Extrude
  unchanged. Tests in `vertex_bevel_round.rs`:
  `cuts_that_meet_stay_separate_points`,
  `a_full_inset_keeps_polygons_without_area_and_selects_every_cut`,
  `the_tool_takes_a_full_inset_on_neighbours_and_undoes_and_reopens`.
  Not built: VX-B18 (Round Level 2, selected neighbours). Not hand-checked.
