## What's new

- The **Bottom** view is turned half a turn: X now points left and Z points down, so it lines up with **Top** as if you looked at the same scene from below. Your models haven't changed, only how Bottom shows them.

## Build log

- Bottom shows -X to the right and -Z up, as measured (WP-90); the maintainer chose this on 2026-12-26 (WP-Q15, branch bottom-view-like-reference). One line in `Camera::basis`, so a view turned onto the work plane follows too. A Bottom backdrop shares Top's placement (BD-06), so it is no longer upside down there, only mirrored, as Back is with Front.
- Test: `all_six_flat_views_look_along_the_planes_axes` now checks the plain directions as well. Not checked by hand on a Mac.
