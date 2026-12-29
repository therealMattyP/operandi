## What's new

- **Alt+O** (Offset Work Plane to Surface) now always gives an untilted Work Plane that faces the axis nearest your view, at the depth of the surface under the pointer. It used to keep the old tilt.

## Build log

- Alt+O follows the measured rule WP-88, which replaces WP-31's "keeps its orientation" (branch work-plane-alt-o). `workplane_edit::unturned_at` replaces `moved_to`. Tests: `wp88_alt_o_gives_an_unturned_plane_facing_the_view` with the spec's examples, and the app's cursor command test. Not checked by hand on a Mac.
