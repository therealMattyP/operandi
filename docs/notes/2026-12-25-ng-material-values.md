## What's new

- A Material Group's board has the rig's value nodes under Add > Value:
  Math (with an Operation menu), Clamp, Linear Blend and Switch. They are
  saved as standard MaterialX nodes, and a material from another
  MaterialX tool shows its float maths as these nodes.
- The colour maths moved to Add > Color (Invert to Add > Value), so the
  only "Math" in the menu is the one with an Operation.
- On a Material Group's board, a wire can now start from an empty input
  and be let go on a free node's output, as on the rig (NG-180).

## Build log

- Plan 3.4 (#1401, NG-271, branch ng-material-values): new
  `nodes/material_values.rs` maps the shared value nodes to MaterialX
  float nodes and back (ports A/B/Min/Max/Blend/Index ↔ in1/in2/low/high,
  bg/fg/mix, which/in1..in10). `NodeEdit::SetOperation` and
  `operandi.nodes.setOperation` change a Math node's operation (one undo
  step). The raw Multiply (Float), Mix (Float), Clamp and Power entries
  left the Add menu. Cycles translates MaterialX `switch` (comparisons and
  mixes). `MathOp.label` gives the rig and materials the same operation
  names. Tests: `material_values` (`ng271_*`), app
  `ng271_the_math_panel_picks_an_operation`. Nothing saved changes format.
- QA (Sylvain, 2026-12-26): the colour submenu "Math" read as the new
  Math, and wires wouldn't start from an input. The submenu is now
  "Color"; the board's empty inputs start wires (`PortDrag::StartWire`,
  was `Pan`, D3) and a new `CanvasStyle::drops_other_side` lets a wire
  land only on the other side, so free nodes' outputs take drops while a
  lifted wire let go on its own output still disconnects (D2). Gesture
  file re-recorded; new test `a_drop_lands_only_on_the_other_side_when_asked`.
