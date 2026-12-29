# `materials/`: shader tree, materials and shading (core)

The layered shader tree (materials, texture layers, groups, masks), its
evaluation into numbers per shading point, and its translation for the
viewport (WGSL) and outside renderers (OSL). Also smooth shading,
gradients, texture locators and render outputs that write material values.

Related areas: [`materialx/`](../materialx/README.md) (graphs and
`.mtlx`), [`nodes/`](../nodes/README.md) (node materials and the node
view), [`openpbr/`](../openpbr/README.md) (the material model).

## Start here

- `shader_tree.rs` with `shader_tree/` (`layers.rs`, `channels.rs`,
  `edits.rs`): the tree's data and its edits. `layer_list.rs` is the list
  the layers live in: copies share them, so an edit copies only the layers
  it changes. Take `&mut` only to change something.
- `shader_eval.rs` with `shader_eval/` (`fold.rs`, `eval.rs`,
  `placement.rs`, `principled.rs`, `baked_value.rs`): folds the tree bottom to top into one
  value per channel, then maps it onto principled surface inputs.
- `shader_wgsl.rs`: that folded value as WGSL for the realtime viewport.
  `shader_osl.rs` does the same as OSL for renderer kits.
- `blender_principled.rs`: the viewport's realtime approximation of Cycles'
  principled surface (GPL-2.0-or-later, adapted code with its notice).
- `material_rename.rs`: renaming a tag across polygons, sculpt cages,
  material masks and stored settings.
- `material.rs`, `material_values.rs`: what a material tag stands for, and
  material-value render outputs.
- `cycles_noise.rs`, `cycles_voronoi.rs`, `shader_func.rs` (+ `.wgsl`):
  procedural textures and node maths on the CPU and GPU, to match Cycles.
- `texture_locator.rs`, `gradient.rs`, `process_occlusion.rs`,
  `shader_instances.rs`, `shader_library.rs`, `shader_layer_menu.rs`:
  named after their feature.
- `dot_field.rs`: many soft dots in space as one lookup table (Stitch
  Holes), read by every renderer.
- `shading.rs`: smooth shading. `colour_math.rs`: the colour picker's
  maths. `editor_color.rs`: organisational colour tags.

## How it fits

Cycles is the source of truth for how a material looks. The shader tree
compiles to plain Cycles / OpenPBR materials; the viewport approximates
them. Fix a viewport difference only when it is a real bug (units,
missing feature, colour, ignored setting). See
[RENDERING.md](../../../../docs/RENDERING.md).

## Testing

- Unit tests: `shader_eval/tests.rs`, `shader_tree/tests.rs`,
  `shader_tree/editor_tests.rs`, `shader_tree/mask_tests.rs`.
- `tests/shader_*.rs`, `gradient.rs`, `env_texture_locator.rs`,
  `material_graphs_saved.rs`, `smooth_shading.rs`, `process_occlusion.rs`.

## Gotchas

- Colours are typed in sRGB and stored linear.
- A change to the folded maths has to change WGSL, OSL and the Cycles
  hand-off together, or the viewport and render drift apart.
