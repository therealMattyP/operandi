## What's new

- **Curves show up in renders.** Turn on **Render Curves** in a mesh's
  **Render** section and its curves and lines render as tubes, round or with
  flat sides. Nothing is added to the mesh. Set the thickness in **Meters**
  or in **Pixels**, which stays the same at any distance.
- Key **Curve End** from 0 % to 100 % and a curve draws itself.

## Build log

- Render Curves (SECTION-CUTS part B, CRV-01 to CRV-84, branch
  render-curves). Rows: core `render/curve_render.rs` on `ItemCommon`, scene
  feature `render_curves`. Tubes: `curve_tools/curve_tubes.rs`, ordinary closed
  meshes handed to the renderer by `operandi-cycles/src/curve_export.rs`, so
  materials, section cuts and renderer kits need nothing new and Cycles'
  interface is unchanged. Pixels are measured in a `Picture`; live views
  hand over again as the view moves only when a curve is in pixels.
- Tests: core `tests/curve_render.rs`, cycles `curve_export_tests.rs`.
- Not built: gradients along a curve and filled closed curves
  (`docs/questions/curves-in-renders.md`). The rows, the Preview and undo
  were tried in the app on Linux; the hand-check list for a graphics card is
  `docs/RENDER_CURVES_GUI_QA.md`.
