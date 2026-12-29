## What's new

- **Opening LXO scenes brings in their texture layers.** Pictures, constants,
  gradients, noise and the other patterns Operandi has now arrive in the
  Shader Tree with their place, effect, opacity, blend mode and Texture
  Locator, so they show in the viewport and in Cycles. Material groups
  limited to a selection set come in too. The import report lists every
  layer that can't come in and why, and **File > Import** names them in the
  status line.
- Modo material presets keep their textures' repeat counts and each
  picture's color space, and gradients on Incidence have the right shape.

## Build log

- LSS-05, 08, 09, 11 (branch lxo-texture-layers). `lxo/texture_import.rs`
  converts through the preset converter's `make_layer`; `shading_import.rs`
  walks the tree, lists what stays out, and takes out a Process, Layer Mask
  or Gradient whose neighbour or driver was lost. Preset fixes on the way:
  `locator_of` read `repeatU`/`repeatV`, which files don't have (they store
  `wrapU`/`wrapV`), and a clip's color space was only noted. Adopting an
  image into another scene lost its Colorspace. Tests: `lxo_textures`.
- LTL-01..110 (measured 2026-12-27): `settled` takes numbers, choices and
  switches from the action list, then the built-in values; a channel a render
  pass changes keeps the item record's (LRP-08). UV rotation, spaces,
  falloff, culling, alpha, swizzling, filtering and clamp come in, for
  presets too. A texture parented to an item follows it. A picture on Solid
  comes in as Cubic. A group on a nameless selection set covers nothing.
- Incidence gradients store 1 - cos(angle), not radians (LTL-51), so the
  preset converter read them wrong; `over_angle` adds keys to keep the
  shape. Gradient inputs with unknown units are left out and listed.
- Checked by hand against the two lxo-scene-shading fixtures: every layer of
  cases.json is in place. Open: `docs/questions/lxo-texture-layers.md`. Not
  built: Weave (ours draws differently, LTX-Q06), image sequences,
  environment and light textures, keys, formats 2.x to 4.x (that reader has
  no Shader Tree).
