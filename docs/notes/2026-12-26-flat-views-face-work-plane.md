## What's new

- With the **Work Plane** on, **Top**, **Front** and the other flat views now turn to face it, so you can work on a slanted part as if it lay flat. Turn it off and they turn back. Perspective and camera views don't move.
- **Grid snapping** follows a slanted work plane in every view.

## Build log

- Flat views on a fixed work plane, WP-90 to WP-100 (GS-Q4, branch flat-views-face-work-plane). `Camera::work_plane` and `view/turned_view.rs`: `Camera::target` stays a world point, and `face_work_plane` moves it to the same numbers on the new plane before the views draw, so Undo, Redo and scene tabs need nothing of their own.
- In a turned view `actual_plane` counts in the plane's axes, and `Camera::plane_normal`, `plane_point` and `work_point` agree with it. `world_plane` is the nearest scene plane, for `Command::ToolClick`.
- Grid snapping used the nearest scene plane's axes on a slanted plane, also in Perspective; it now uses the plane's (WP-62, WP-97).
- Layouts save a view's own numbers (WP-91), so a flat view opens right whatever plane the scene has. No change to the scene file.
- Our choices, from the spec: switching a view's type keeps the scene point in its middle (WP-94), and a saved plane opens with the views turned (WP-100).
- An unturned plane that faces sideways only moves the views (WP-95), and one aligned to an upright face turns them (WP-90). Both used to be saved without a turn, so `fixed_with_frame` now stores the turn for every plane except the ground's own axes, and `Workplane::unturned` makes the other kind. Planes aligned to an upright face and saved before this read as unturned until they're aligned again.
- Not measured: `docs/questions/flat-views-on-the-work-plane.md`.
- Tests: `view/turned_view_tests.rs`, with the spec's planes T and M. Not checked by hand on a Mac.
