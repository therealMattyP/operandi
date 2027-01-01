# `view/`: 3D view helpers (app)

The pieces a 3D view uses that aren't the view's own input and drawing:
the camera and navigation, picking, snapping, tool views (Slice, Path
Slice, Duplicate, hauls), subdivision display, per-view display
settings, the view header's buttons and the Viewport Properties panel.
The view itself (input and drawing) is in
[`viewport/`](../viewport/README.md).

## Start here

- `camera.rs`, `view_nav.rs`, `view_fov.rs`, `orbit_selected.rs`,
  `cursor_wrap.rs`, `trackball_offer.rs`: looking around.
- `view_home.rs`: the default look views open at (launch, new scene).
- `pan_zoom_2d.rs`: 2D Pan/Zoom in Camera views. It scales the lens and
  slides the picture (`Camera::view_shift`); it never moves the eye.
- `view_lock.rs`: locked flat views zoom and pan together. It compares
  each locked view with last frame, so new navigation needs no code there.
- `picking.rs`: the surface shared by display and component picks. Picks
  project the mesh once per pointer move.
- `snapping.rs`, `snap_service.rs`, `snap_kinds.rs`, `snaps_panel.rs`:
  snapping, the tool chain's snapping layer, and the Snaps panel
  ([SNAPPING.md](../../../../docs/SNAPPING.md)).
- `slice_view.rs`, `path_slice_view.rs`, `path_tool_view.rs`,
  `duplicate_view.rs`, `haul_view.rs`: tools' viewport sides.
- `subdivision_view.rs`: smooth surfaces in the view.
- `view_display.rs`, `view_display_ui.rs`: per-view display settings.
- `viewport_buttons.rs` (+ folder), `viewport_properties.rs` (+ folder):
  the header buttons and Viewport Properties.
- `action_center_menu.rs`, `action_center_click.rs`, `handle_tips.rs`,
  `handle_ids.rs`.

## Testing

23 `*_tests.rs` files here, plus `viewport_buttons/tests.rs` and
`viewport_properties/tests.rs`. `scripts/check-fast.sh snapping` etc.

## Gotchas

- Picking and snapping run on every pointer move over big meshes. Never
  scan every polygon per point or per pixel.
