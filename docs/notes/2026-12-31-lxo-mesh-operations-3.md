## What's new

- **Clones of other meshes** in LXO scenes come in. **Array**, **Clone**,
  **Mirror**, **Radial Array**, **Scatter Clone**, **Curve Clone** and
  **Pen Clone** steps have **Sources**: the meshes to copy instead of the
  step's own polygons.
- **Polygon Bevel** steps can follow a **Profile Curve**, a curve in another
  mesh. Reshape the curve and the bevel follows. LXO scenes bring theirs along.
- **Loop Slice** steps have **Positions**, for loops at places of your own, and
  LXO scenes bring theirs along.
- **Curve Extrude** and **Radial Sweep** steps have **Source**: keep the
  polygons you sweep, or take them away. LXO scenes come in with the right one.
- **Straight lines and Bezier curves** in LXO scenes come in. They were left
  out.
- The import report no longer lists settings that did come in.

## Build log

- LXO import, part three (LMO-110 to 152, branch lxo-mesh-operations-3).
  `lxo/mesh_op_list_import.rs` reads `ARRY` lists and the text items that
  drive them; `phase1.rs::curves` reads `LINE` and `BCRV`.
- Sources: `meshops/meshop_clone_effector.rs::original`. Profile Curve:
  `meshops/meshop_bevel_profile.rs`. Source: `curve_tools/curve_ops.rs` and
  `meshops/meshop_radial_sweep.rs`. Positions: `meshops/meshop_loop_slice.rs`.
  Each is saved only once it is used (five `.feature` files).
- `OpDef::shown` gives a panel the values a file leaves out.
- Tests: `lxo_mesh_op_sources.rs`, 17 measured scenes point for point. All 222
  measured scenes were compared; the differences left are LMO-Q14 to Q18 in
  docs/questions/lxo-mesh-operations.md. Not checked by hand.
