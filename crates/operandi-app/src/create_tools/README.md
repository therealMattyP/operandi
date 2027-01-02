# `create_tools/`: Main tab tools UI (app)

The app side of making things: primitives (drawing in the view and their
Tool Properties), numeric Cone, Ellipsoid and shape panels, the Draw curve
tools, Polygon Pen, Contour, the Curve tab, Guides and Solid Sketch. The
geometry is in core ([`primitives/`](../../../operandi-core/src/primitives/README.md),
[`curve_tools/`](../../../operandi-core/src/curve_tools/README.md)).

## Start here

- `primitive_input.rs`: how a drag in the view becomes a primitive's
  size (shape-specific).
- `shape_plane.rs`: between the screen and a shape's own numbers, which
  run along a fixed work plane (WPT-10..16).
- `primitive_panel.rs`, `shape_panel.rs`, `cone_panel.rs`,
  `ellipsoid_panel.rs`: Tool Properties for primitives.
- `draw_tools.rs`: Curve, B-Spline and Bezier drawing.
- `spiral_tool.rs`, `spiral_drag.rs`, `spiral_step_panel.rs`: the Spiral tool and its Mesh
  Stack step's rows (handles: `viewport/spiral_view.rs`).
- `patch_curves.rs`: Draw Patch (Patch Curves).
- `pen_interactive_ui.rs`, `contour_ui.rs`, `guides_ui.rs`,
  `solid_sketch_ui.rs`, `curve_tab.rs`, `curve_hands_on.rs`.
- `radius_feedback.rs`: the shaded circle while dragging a radius.

## Testing

Plenty of `*_tests.rs` here, driven through real pointer and key events:
`primitive_ui_tests.rs`, `primitive_modifier_tests.rs`,
`draw_tools_tests.rs`, `draw_point_mode_tests.rs`,
`pen_interactive_tests.rs`, `solid_sketch_ui_tests.rs`,
`patch_safety_tests.rs` (live patches against every command).

## Gotchas

- Panels are declared as data for the shared form (UIC-80..125), not
  drawn by hand. Copy an existing panel.
