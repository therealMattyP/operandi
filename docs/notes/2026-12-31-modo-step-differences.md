## What's new

- **Edge Bevel** steps in the Mesh Stack have **Mitering Offset**, like the
  tool, and imported ones use it.
- **Bridge** in **Curve** and **Smooth** no longer bulges the sides that should
  run straight.
- **Slide** works round corners: the whole run goes to the same side, the
  inside corner stays put, and **Duplicate** no longer refuses.
- **Freeze** steps follow a curve's bends and use **Curve Refinement Angle** with
  **Fixed Spans** too.
- **Convert UV to Mesh** steps keep the mesh and add the flat copy beside it.
  Steps in older scenes still give the flat copy alone; **Keep Mesh** switches.

## Build log

- Mesh Stack steps that differed from the measured results
  (LXO-MESH-OPERATIONS part 4, branch modo-step-differences).
  - Edge Bevel passes its mitering on as support (`mesh_stack_tools.rs`).
  - Bridge: a column with a zero tangent at either end runs straight, tool
    and step (BZT-01..03, `edges/bridge.rs`).
  - Edge Slide, tool and step: ESC-01..13 (`edges/edge_slide.rs`,
    `edge_slide_duplicate.rs`). All measured open chains match, point
    numbers and polygons included. Symmetry keeps the old side rule. With a
    UV map name the step changes nothing (ESC-30).
  - Freeze step on open curves: FZC-01..12 (`curve_tools/curve_walk.rs`).
    Exact with Fixed Spans or from 0.3 radians up; below that close, not
    exact. The Freeze command cuts as before.
  - Convert UV to Mesh has `keepMesh` (`uv_to_mesh_keeps_mesh.feature`,
    answers MOQ-55).
  - Tests: `mesh_step_measured.rs`, `edge_slide_corners.rs`,
    `meshop_freeze_curves.rs`. Open: docs/questions/edge-slide.md,
    freeze-curves.md, bridge-step.md. Not checked by hand.
