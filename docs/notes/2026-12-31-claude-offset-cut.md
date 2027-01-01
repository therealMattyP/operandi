## What's new

- **Offset Cut**, on the **Edge** tab, cuts a strip of even polygons along a
  Boolean's seam (or any seam you select), so **Edge Bevel** comes out clean on
  curved surfaces.

## Build log

- Step 2 of Offset Cut (#928), our own design; plan and measurements in the
  issue. `slicing/offset_cut/`: `surface.rs` walks lines over the surface,
  `seam.rs` spaces the seam's points and finds the loops round it, `rungs.rs`
  makes the cross lines, `cut.rs` cuts the polygons, `carry.rs` carries UVs,
  maps and edge data (`boolean_maps::Cuts` now takes any mesh). Tests:
  `offset_cut.rs` on the fifteen shapes of `offset_cut_shapes.rs`.
  Left for step 3: strips in tight places are refused, not narrowed. Left for
  step 4: rows of polygons and a Mesh Stack step. It refuses a
  falloff. The icon `edge-offset-cut` is a PLACEHOLDER:
  a studio render (UIC-22, UIC-23), accepted by Jason 2026-12-31 only until a
  new design replaces it. Not hand-checked.
