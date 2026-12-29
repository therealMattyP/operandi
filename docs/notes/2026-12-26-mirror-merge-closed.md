## What's new

- **Mirror** with **Merge Vertices** on no longer empties a closed mesh that
  sits centred on the mirror plane. The original polygons stay.

## Build log

- #2212, DUP-Q09. When a merge leaves two polygons on the same points, both go
  only if they face opposite ways (an internal wall, MR-43); facing the same
  way, only the copy goes. `duplication/duplicate.rs` `coincident_faces`, so
  Clone, Array, Radial Array and Scatter follow it too. Tests:
  `a_closed_mesh_mirrored_onto_itself_keeps_its_own_polygons`,
  `copies_on_top_of_the_source_leave_one_surface`,
  `mirror_at_its_defaults_keeps_a_closed_symmetric_mesh`. Three or more
  polygons on the same points are left as they were. Not hand-checked.
