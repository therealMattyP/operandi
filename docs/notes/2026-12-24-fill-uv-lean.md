## What's new

- Orbiting big scenes whose meshes have UVs, textures or vertex maps is
  about as fast as scenes of plain meshes now, unless the view shows
  weight map or UV distortion colours. Nothing looks different.

## Build log

- Full fills in untinted views draw through `vs_fill_uv` (branch
  fill-uv-lean, follows PRs 2307 and 2334): `UvOut` has `LeanOut`'s six
  outputs, the UVs riding in the fourth numbers of the normal and the
  item's own point, and no tints. `graphics/gpu.rs` `full_fill_pipeline`
  picks it unless a look of the view has Show Weight Maps or Show UV
  Distortion on (`op_tint` reads the tints only then); those views keep
  `vs_fill_trim`. One more fill pipeline per material shader. Measured
  first with a throwaway probe: a 47M-triangle model kept in full corners
  drew in 25.7 ms with six outputs and 35.1 ms with `TrimOut`'s nine
  (M1 Max), so the outputs cost, not the 52-byte corners. Tests:
  `fill_lean_tests.rs` `trimmed_outputs_draw_textured_items_the_same`,
  `trimmed_outputs_draw_a_tinted_view_the_same`. Not hand-checked.
