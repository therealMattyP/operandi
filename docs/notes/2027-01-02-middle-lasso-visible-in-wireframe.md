## What's new

- In a **Wireframe** view, a middle-button lasso now takes only what is visible, as in Modo. The right-button lasso and paint selection still reach both sides.

## Build log

- Middle lasso in Wireframe is visible only (branch
  middle-lasso-visible-in-wireframe). Measured rules LSH-50, LSH-51; an
  angled cube in Edges gives 12 with the right button, 9 with the middle.
  Takes back the middle-button half of #2318 in `viewport/lasso_select.rs`;
  that report keeps paint and the right button. Shaded views, Ignore Shading
  Style and the other Polygon Selection choices are unchanged. Test:
  `wireframe_lasso_reaches_both_sides_with_the_right_button_only`.
- Deliberate difference from Modo, decided by the maintainer 2027-01-02
  (LSH-15): a point exactly behind another point or an outline of its own
  mesh is always hidden, so a cube in a flat view gives its 4 near edges
  every time. In Modo that tie varies from try to try (LSH-14). Our hidden
  test already did this; now
  `what_lies_exactly_behind_a_cubes_outline_is_always_hidden` says so.
