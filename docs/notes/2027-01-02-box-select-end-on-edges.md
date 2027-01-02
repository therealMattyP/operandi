## What's new

- **Box and lasso select** now judge a partly covered edge by its two ends, as Modo does. An edge whose middle is behind another part of the same mesh is selected, and one with a covered end isn't. With partial selection on, the middle still decides.

## Build log

- Lasso in shaded views tests both ends of an edge instead of its middle
  (branch box-select-end-on-edges, found while measuring #3226). Measured
  rules LSH-10, 42, 60, 103: `edge_free` in `viewport/lasso_select.rs`,
  `Surface::in_front` in `view/picking.rs`. The ends are tested at their
  smoothed positions on subdivided meshes (LSH-104). Another mesh still
  hides an edge by covering its middle (LSH-43, the maintainer's rule).
  #3226 itself is no bug: a cube's end-on edge is skipped in shaded views
  and taken in Wireframe, same as measured (LSH-01), and a test now says
  so. Tests: `viewport/lasso_select_tests.rs`, `lasso_ui_tests.rs`. Not
  hand-checked.
