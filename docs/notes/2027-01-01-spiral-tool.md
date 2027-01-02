## What's new

- **Spiral** is a new curve tool (**Curve** tab, and under **Curve** in **Main > Draw**): click a start and an end for a coil with 12 turns, and go on clicking to extend it along a smooth line. Every point has its own **Radius**, **Turns** and **Bias**, with handles to drag in the view. Set **Wind By** to **Spacing** to type an exact distance between coils, for screw threads.
- The spiral stays in the **Mesh Stack** as a **Spiral** step, so you can change or animate it later. Add **Strand Tubes** above it for a solid wire.

## Build log

- Spiral tool and step (Jason, 2027-01-01; our own design). Settings and
  edits: `curve_tools/spiral.rs`; the curve: `spiral_shape.rs`. Turns along a
  stretch are a rational quadratic, so they are exact at the rings, never run
  back, and cut in two exactly. A ring put on the line carries what it
  differs by from the plain rules (`Carry`), which keeps the curve where it
  was. Points sit at even parts of a turn from the start, whatever rings
  there are.
- Step `curve.spiral.item` (`meshops/meshop_spiral.rs`). Rows follow the
  current ring and each ring has channels of its own, as DForm's;
  `meshops/step_rings.rs` now picks between the two.
- Tool: `create_tools/spiral_tool.rs`, a Draw tool whose points are the
  step's. Points land and move through the Curve tool's own code
  (`place_draw_point`, `dragged_beside`). Handles: `viewport/spiral_view.rs`.
- Tests: `spiral_tests.rs`, `tests/spiral_step.rs`, `spiral_tool_tests.rs`.
- Wind By (Jason, after the first try): Turns, or an exact Spacing per ring for
  screw threads. The turns then follow (`SpiralOptions::settle`), coils are
  even and the radius runs straight; Easing and Bias grey out. The Turns row
  becomes the Spacing row (`OpDef::field_replaced`).
- Undo: each click or drag is a step while the tool is on; dropping it joins
  them into one per spiral (`command_exec::join_gestures`), which Jason asked
  for after trying it. Curve, Bezier and B-Spline still leave one per click.
- Hauls (Jason): `[[session]] Spiral` and the step's row in
  `factory-hauls.toml`. On the last ring Turns and Spacing drive the stretch
  before it (`SpiralOptions::wound_from`, `step_rings::hauled_channel`). The
  tool's left button places points, so Radius is on the middle one there.
- Tips: `27-spiral-1-draw` to `27-spiral-3-spacing`.
- Icon: `curve-spiral` from the icon studio, blue in the toolbox and violet in
  the Mesh Stack.
- Not done: closed spirals, bend handles on the line
  (`docs/questions/spiral.md`).
  Not hand-checked.
