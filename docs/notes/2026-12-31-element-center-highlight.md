## What's new

- With the **Element** Action Center, the point, edge or polygon you're about to pick lights up in every selection mode, not only polygons in **Polygons** mode.
- In a Wireframe view, **Element** can also pick points and edges at the back.
- In **Items** mode, clicking a polygon or edge with **Element** puts the center exactly where you clicked, not in the middle.

## Build log

- Element pick and hover follow the measured rules ELP-01..21 (answers
  AS-Q2). The pick already took any kind in every component mode; only a
  polygon in Polygons mode lit up. `viewport/center_hover.rs`
  `element_hover`, `viewport/tweak_view.rs` `element_pick_active`,
  `viewport/handle_drag.rs` `pick_element_center`. Tests:
  `center_hover_tests.rs`, `ac_item_press_tests.rs`.
- Our own rules: a click on nothing changes nothing (ELP-10), the front one
  of lined-up points wins (ELP-21), the reach is the Hit Size setting.
- Not built: Bend picking its center from Element (ELP-26).
