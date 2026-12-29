## What's new

- **Extrude** now works on a selected curve: it becomes a strip of polygons
  moved by the extrude amount (#1868).
- **Bridge** can join a polygon to a curve: select both and the curve
  becomes one end of the bridge (#1868).

## Build log

- #1868 part 3, spec `curve-in-mesh-1868` v4: CM-05/CM-13 Extrude ribbon
  (`polygons/extrude_curve_ribbon.rs`, editor pass
  `editor/preview_extrude_curves.rs`, which gives the mesh fresh
  identities), CM-07/CM-14/CM-15 Bridge face to curve
  (`edges/bridge/bridge_curve.rs`), sampling in
  `curve_tools/curve_tool_samples.rs`. Bend samples and corner joins are
  our own rule (Jason 2026-12-24), not measured: CMB-Q4/Q5 in
  `docs/questions/curve-in-mesh.md`. Tests: `curve_extrude_bridge_1868.rs`.
  Not hand-checked.
