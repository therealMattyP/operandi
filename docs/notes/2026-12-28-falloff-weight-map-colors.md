## What's new

- **Falloffs** now have their own colors, apart from weight maps: the mesh
  keeps its own color where the falloff has no effect and blends to the
  selection color where it has full effect.
- Both can be changed in **Preferences > Display > Colors**: **Falloff
  Range** for falloffs, and the new **Weight Maps** section for weight maps
  (still grey-green, red and blue to start with).

## Build log

- Falloff and weight map colors split (Greg via Jason, 2026-12-28; branch
  falloff-weight-map-colors). The fill shader reads both from the Look
  uniform (`gpu_scene.rs` `TINT_WGSL`, `tint_rows`); `Tint::falloff` marks a
  falloff's corners and brings the polygon's unselected color, because a
  selected polygon's fill is already the selection color. Falloff Range >
  Cool and Warm existed but only reached the dots; unset, they now follow
  the mesh and Selection colors. Hazy Gray and Pewter keep their own pair,
  which now shows on surfaces too. Tests:
  `falloff_colours_are_their_own_and_follow_mesh_and_selection`,
  `weight_map_colours_follow_the_preferences`. Not hand-checked on a Mac.
