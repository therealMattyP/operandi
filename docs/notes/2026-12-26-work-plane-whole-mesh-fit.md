## What's new

- Turning on the **Work Plane** with nothing selected, or with several polygons selected, now places it in the middle of them and lines it up with their edges. It no longer depends on the view you are in, and several selected meshes count together.

## Build log

- Fit to a whole mesh or to two or more polygons follows the measured steps (WP-42c, WP-42g, branch work-plane-whole-mesh-fit), which replace WP-Q2 and, for closed meshes, WP-Q4. All of it is in `transforms/workplane_mesh_fit.rs`, as revised after the research check on 57 new meshes. One selected polygon keeps WP-20.
- Tests: `wp42_whole_meshes_match_the_measured_planes` (meshes A, B, D, E, F, H and I of WP-42h), `wp42_several_polygons_are_fitted_together_in_any_order` (G), `wp42_edges_between_selected_polygons_do_not_count` (J), `wp42_a_lone_near_even_triangle_follows_its_second_edge`, `wp42_hidden_polygons_do_not_count`, `wp42_selected_meshes_are_fitted_as_one`. Mesh C is a known miss of the steps and isn't tested.
- Two tests that expected a closed box to take the view's plane now expect the measured plane.
- Not built: with no mesh selected at all, the reference fits the last selected one; ours still takes the plane facing the view. Not hand-checked.
