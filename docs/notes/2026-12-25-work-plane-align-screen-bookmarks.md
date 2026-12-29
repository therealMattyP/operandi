## What's new

- **Viewport Properties > Visibility** has a **Displacements** switch under
  **Performance**. Off, materials don't move the surface in that view, which
  keeps heavy scenes quick. Renders don't change.
- **Viewport Properties** opens tall enough to show a tab's last row.
- **Work Plane Settings** can bookmark a work plane. **Assign Bookmark…**
  names the selected polygons (or removes or renames a name), and **Use
  Bookmark** selects them again and aligns the plane to where they are now.
  Scripts have `operandi.workPlane.addBookmark`, `useBookmark`,
  `renameBookmark` and `removeBookmark`.

## Build log

- Grid settings spec v2, GS-42 to 42f and GS-45; builds on
  grid-work-plane-settings. `transforms/workplane_bookmarks.rs`,
  `viewport/work_plane_bookmarks_ui.rs`.
- A bookmark is a name on polygons, stored with the polygon sets under a
  reserved prefix and kept out of every set list. LWO, LXO and USD
  files don't carry them; the export report says so.
- Use on a name no selected mesh has changes nothing and says so (GS-42c).
- `panel::content_height` left out the spacing after each bar and row, so a
  long tab came up short; `every_tab_opens_showing_its_last_row`.
- Lock Plane to Origin is left out: our automatic plane never leaves the
  origin, so it would do nothing (GS-41b).
- Align to Screen, Show Pivots, Show Centers, Use Shader Tree and Use
  Texture come in later pull requests.
- Tests: `tests/workplane_bookmarks.rs`, `work_plane_bookmarks_ui_tests.rs`,
  `displacements_off_leaves_the_surface_where_it_is`,
  `displacements_starts_on_above_mesh_smoothing`. Not checked by hand on a Mac.
