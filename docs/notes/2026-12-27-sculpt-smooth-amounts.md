## What's new

- **Sculpt brushes** grey out **Offset Amount** and **Smooth Amount** when they
  don't change your stroke, and say why when you point at them. **Smooth** and
  holding **Shift** always work at full strength. **Smooth Amount** is for
  **Uniform** and light pen strokes with **Low Pressure**.

## Build log

- SF-17, SF-19, UIC-92, UIC-117. Panel only, strokes are unchanged.
  `sculpt_ui.rs` `offset_amount_unused` and `smooth_amount_unused` say when a
  brush reads each amount; the fields, the brush hint and the middle-drag
  share them. A middle-drag no longer changes Offset Amount while it's greyed
  (Smooth, or Offset Mode Absolute). Tests:
  `strength_fields_are_live_only_when_a_stroke_reads_them` compares real
  strokes at 1 % and 100 % (Attenuate isn't in it: it needs a multires mesh),
  `middle_drag_says_when_offset_amount_is_not_used`. Not hand-checked.
