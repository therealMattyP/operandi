## What's new

- **Smooth** no longer flattens coarse meshes when you click, hold and drag. It
  evens the surface out gradually, and the same goes for smoothing with
  **Shift**.
- **Offset Amount** sets how strong **Smooth** is, and a middle-drag changes it.
  **Smooth Amount** sets how strong smoothing with **Shift** is.

## Build log

- SML-01..12 (branch sculpt-smooth-limit). A Smooth sample still takes two full
  averaging steps, but moves a point at most 0.1 x Amount x radius x tip weight
  (`sculpt.rs` `limited_smooth_sample`). Ctrl, Uniform, Low Pressure and weight
  map smoothing are unchanged (SML-11). Takes back the greying from PR #2709 in
  `sculpt_ui.rs`. Tests: `tests/sculpt_smooth_limit.rs` holds the spec's numbers;
  `strength_fields_are_live_only_when_a_stroke_reads_them` and
  `middle_drag_says_when_offset_amount_is_not_used` follow the new rule. Open:
  `docs/questions/sculpt-smooth-limit.md`. Not hand-checked.
