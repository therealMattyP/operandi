# Pen pressure on Move and Emboss

Move and Emboss scale each step of the drag by the pressure at that moment
(PPR-11 to PPR-17). Not measured yet:

- **PPR-Q4 (open).** The Tablet Nozzle with Strength set to None, Speed or
  Both, or Sensitivity Low or High. Until then the pressure at the press
  holds for the whole stroke, as before (`sculpt_ui.rs` `grab_pressure`).
- **PPR-Q5 (open).** Whether Emboss counts the length of the pointer's path
  or the straight distance from the press. It keeps the sideways distance
  from the press, as before.
- **PPR-Q6 (open).** Dragging back towards the start at a different
  pressure. Each step back is scaled by its own pressure too.
- **PPR-Q7 (open).** Pressure on the other sculpt and paint brushes. They
  stay as they were.
