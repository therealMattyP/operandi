## What's new

- **Radial Align** has a new **Keep Curve** option. It makes a selection round and keeps the curve it sits on, so a circle on a cylinder or ball no longer leaves a flat spot. It is also in the **Radial Align** step of the Mesh Stack.

## Build log

- Radial Align's Keep Curve, off by default (Operandi's own addition, asked for by the maintainer 2026-12-31; no reference behaviour; branch radial-align-keep-curve). `deformers/radial_align_surface.rs`: flat targets as before, then moved along the run's normal onto the old mesh, rounded between its points (`Surface::at` is exact on balls and cylinders). Saved step: `radial_keep_curve.feature`. Tests: `radial_align_surface.rs`. Costs about the same as Keep Curve off (qa profile, 17,692 polygons of a 90,000-polygon mesh, 4 cores: 36 ms either way; `keep_curve_speed_probe`). Not hand-checked. Not built: following the subdivided surface instead of the cage.
