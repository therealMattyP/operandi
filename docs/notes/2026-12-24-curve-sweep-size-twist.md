## What's new

- **Curve Sweep** has **Scale** and **Twist**: keys along the curve make
  the tube taper, swell or turn. An older Operandi keeps such a step in the
  file but doesn't run it.

## Build log

- Curve Sweep's Scale and Twist along the curve (CSW-70..88; the maintainer,
  2026-12-24, branch curve-sweep-size-twist). Two lists of keys on the step
  (`FieldKind::AlongPath`, drawn by the gradient editor's strip and key
  list), over the curve's length. `curve_tools/ring_shape.rs` is the one
  place that turns a key's shape into the animation curves' slopes;
  `path_tools::sweep_shaped` places the rings. The step's own version is 2;
  the scene file version is unchanged. Not measured, so not built: extra
  shapes, Deform points, a falloff. Tests: `meshop_curve_sweep_keys.rs`
  (the measured ring sizes and turns), `along_path_row_tests.rs`. Not
  hand-checked.
