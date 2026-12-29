## What's new

- **Align to Screen** in **Work Plane Settings**: with the automatic work
  plane, points you click with the Pen, the curve tools, Create Vertex and
  similar land on a plane facing you. The **Work Plane** button shows a star
  while it's on. Command: `operandi.workPlane.alignToScreen`.
- **Work Plane Tool** in **Work Plane Settings**: click in the view to place
  the work plane, turn and lift it with handles, and untick **Preview** when
  it's right. Command: `operandi.workPlane.tool`.
- **Show Pivots** and **Show Centers** in **Viewport Properties >
  Visibility**: see items' pivots and centers in a view while you model
  (None, Selected or All).
- **Use Shader Tree** and **Use Texture**, under **Performance** there: show
  one view's surfaces in plain grey, or in their materials' own colours.

## Build log

- Grid settings spec v3, GS-40 to 40d; builds on
  work-plane-align-screen-bookmarks. `viewport/align_to_screen.rs`.
- An app setting (Units preferences), never in the scene.
- Shapes, Solid Sketch and tool centres keep the automatic plane; not
  measured: `docs/questions/work-plane-align-to-screen.md`.
- GS-43: `create_tools/work_plane_tool.rs`, a utility tool like Guides. Its
  own undo steps are tied to the scene's (`undo_step_mark`), so Undo takes
  back the newest of either. Unticking Preview is one `Command::Workplane`.
  Not built, not measured: `docs/questions/work-plane-tool.md`.
- GS-44, GS-45: saved per 3D view (`Drawing`), so never in the scene. The
  marks are Pivot and Center mode's (`item_frame_markers.rs`). The switches
  are bits in the Look uniform (`Look::left_out`), read by
  `op_leaves_out`; the untextured colours were already on the card for Lux's
  own Use Textures. Open: `docs/questions/view-marks-and-material-switches.md`.
- Tests: `align_to_screen_tests.rs`, `item_frame_markers.rs`,
  `viewport_properties/tests.rs`, and a drawn picture of each switch in
  `viewport_transparency_capture_tests.rs` (software graphics). Not checked by hand on a Mac.
