# `viewport/`: one 3D view's input and drawing (app)

A 3D view's pointer and key input (tools, handles, selection, navigation)
and drawing one view (scene, wireframes, overlays, handles, falloffs).
The owner file `../viewport.rs` declares the files and shared helpers.

## Start here

- `pointer_input.rs`: `viewport_input`, the view's event loop. It filters
  the frame's events and hands each to a named method:
  - `pointer_press.rs`: `primary_press` and `non_primary_press`. Each asks
    a short list of claimants in turn (modes, brushes, click tools, the
    Pen); the first that takes the press ends the search.
  - `pointer_press_gesture.rs`: `primary_press_gesture`, the gesture a
    left press starts when nothing claimed it (navigation, a handle, a
    falloff, the live tool's drag, a selection).
  - `pointer_release.rs`: `pointer_released` and `finish_gesture`.
- `view_ui.rs`: `view_ui`, drawing one view. It picks the scene to show,
  then calls the pieces in drawing order:
  - `view_grids.rs`: background and grids.
  - `view_world.rs`: the graphics-card frame (`WorldFrame::build`, in
    named phases: looks and lights, items, point dots, edges, tag
    outline).
  - `view_projected.rs`: the projected path, for geometry the graphics
    card doesn't hold (a numeric tool's preview, a primitive being drawn).
  - `view_components.rs`: points and edges drawn with the painter.
  - `view_overlays.rs`, `view_tool_handles.rs`, `view_pen_draft.rs`: the
    HUD, tool overlays, handles and drafts over the scene.
- `handles.rs`, `handle_drag.rs`, `plane_handles.rs`: the live tool's
  handles and dragging them. Tool-specific handles: `*_handles.rs`,
  `bend_view.rs`, `bend_box_view.rs` (DForm), `bend_box_home.rs` (whose bend it shows: the tool's or a Mesh Stack step's), `bend_ring_shading.rs` (its ring shading), `deform_box_view.rs` (the box it works in), `tweak_view.rs`, `tweak_through.rs` (Always Raycast off), `element_handle.rs`
  (Element Move's handle). `edge_weight_labels.rs`: Edge
  Weight's Show Weight labels (SW-10).
- `center_drag.rs`, `right_press_center.rs`: placing the Action Center
  with a left press off the handle and with a right press (UIC-318,
  UIC-320). `press_placement.rs`: the rule both share (depth, main axis,
  5 mm step).
  `center_hover.rs`: what the pointer shows before that press (Automatic's
  snap marker, Element's polygon highlight; #1844).
- `pick.rs`, `pick_glyphs.rs`, `select_click.rs`, `lasso_select.rs`:
  picking and clicking. `wireframe_click.rs`: what a click takes, adds or removes
  in a Wireframe view (both sides, WFP-01..14, 40, 41). `edge_on_polygons.rs`:
  a Wireframe paint stroke takes polygons seen edge-on (#2972).
- `gesture.rs`, `nav_cursor.rs`: navigation gestures and the pointer they
  show (its orbit, pan and zoom shapes: `input_devices/nav_pointer.rs`).
  `view_overlays.rs` `show_mode_pointer` shows the crosshair for
  Vertices, Edges, Polygons and Materials (`input_devices/mode_pointer.rs`);
  `tool_pointer.rs` says when a tool's pointer shows instead (UV views:
  `uv_view/uv_pointer.rs`).
- `falloff_view.rs`, `falloff_screen_view.rs`, `falloff_drag.rs`:
  falloffs in the view. `kit_falloff_view.rs`: the handles of falloffs from
  kits. `falloff_weights.rs`: the weights the views shade by, kept until
  something changes, and the mesh sizes they stop at.
  `falloff_marks_gpu.rs`: their dots and Show Edge lines, drawn by the
  graphics card when there are many. `unpaired_points.rs`: Symmetry's
  points without a mirror partner, drawn the same way. `stack_ghost.rs`: the
  Mesh Stack's Shade ghost, also drawn by it. `selection_normals.rs`: Show
  Selection Normals' dashed lines, the same way.
- `base_memo.rs`: values computed once per drag (`BaseMemo`).

## Testing

`handle_tracking_tests.rs`, `item_outline_tests.rs`,
`item_rollover_tests.rs`, `meshop_handles_tests.rs`,
`pick_glyphs_tests.rs`, `work_plane_tests.rs`. Most tool gestures in the
view are tested from their own area (for example `tools/` and
`create_tools/`), through real pointer events.

## Gotchas

- Anything derived only from the drag's start scene (handle frames,
  rails) belongs in `BaseMemo`, computed once per drag, not per frame.
- `view_ui` reads the shown scene out of the editor while it fills the
  drawing caches, so its middle can't call `&mut self` methods. Code that
  must change a cache there takes just the parts it needs (`WorldFrame`);
  read-only code is a `&self` method.
- `orbit_items.rs` shares the evaluated item list's placements, polyline
  indexes, and resident, smooth and parked candidates between drawing passes.
  Camera projection still runs per view. Rig pivots and simulated poses can
  move items without changing the item-list stamp.
- Dense meshes draw as boxes when their wireframe would be too heavy
  (`dense_box.rs`).
