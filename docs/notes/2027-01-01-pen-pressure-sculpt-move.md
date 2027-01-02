## What's new

- **Move** and **Emboss** now follow your pen pressure all through the drag. Press harder and the surface follows the pen more closely from there on. Before, they kept the light pressure of your first touch for the whole stroke, so the surface barely moved.

## Build log

- Move and Emboss read the pressure at each pointer step instead of once at
  the press (#3184, PPR-10 to PPR-18, branch pen-pressure-sculpt-move).
  `sculpt.rs` `PressureTravel`, `grab_to`, `emboss_to` and `capture`;
  `sculpt_ui.rs` `grab_pressure`. Mouse strokes and every other brush are
  unchanged. Tests: `sculpt_pen_pressure.rs` in core, and
  `move_follows_pen_pressure_through_the_drag` and the two tests after it in
  `sculpt_ui_tests.rs`. Other Nozzle settings keep the pressure at the press
  until they are measured (docs/questions/pen-pressure.md). Not hand-checked
  with a real pen in Operandi.
