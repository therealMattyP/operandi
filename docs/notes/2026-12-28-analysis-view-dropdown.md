## What's new

- **One Analysis button** at the top of each 3D view replaces the
  **Weightmaps**, **Edge Weights** and **UV Distortion** buttons, and adds
  **UV Checker**, **UV Boundaries** and **Curvature**. Right-click it to tick
  the ones you want, then click it to switch them all off and on together.
- **UV Boundaries** now shows the cuts of the UV map you have selected, not
  always the first one.

## Build log

- The view header's Analysis button (the maintainer, 2026-12-28; a departure
  from the reference's header, UIC-25 extended).
  `view/viewport_buttons/analysis.rs`, tests in `analysis_tests.rs`. New
  commands `operandi.view3d.toggleAnalysis` and `operandi.view3d.showChecker`.
  The set a click brings back is one for all views, in
  `analysis-views.json`. Its glyphs are drawn, as the maintainer asked, to
  match the header's others.
- `gpu_scene.rs` `uv_seams` reads `uv_maps::current_map` (it was the first
  map, marked provisional). Test: `uv_seams_are_uv_island_borders`.
- A Tips window page about the button, marked as news:
  `assets/tips/17-analysis-button` (UIC-334).
