## What's new

- Gradients with thin stripes or hard steps render as drawn. Detail finer than
  1/64 of the gradient came out uneven or went missing.
- `item.name` takes an item: `item.name Lid item:19` renames item 19 without
  selecting it.
- Python's `put_items` gives a `material` to a part that already exists. It
  used to do nothing and say it had.
- MCP bridge: a material or texture that can't show says why (glass with
  Refractive Index 1, an Image Map on a part with no UVs, Diffuse Amount on a
  Principled material, a texture far bigger than the part, a misspelled
  material name). `texture_size` sets a texture's size in metres, a new layer
  answers its locator item, and `render_settings_set` has `tone_mapping` and
  `tone_amount`. The help names the right light shapes, render defaults and
  every Gradient input.

## Build log

- AI skills testing, fourth list, materials and lighting (branch
  findings-materials, on top of bridge-findings-uv and split-put-items).
- `Curve::ramp_samples` picks the renderer ramp's steps: 64 for plain curves as
  before, up to 2,017 for close keys and steps. Old sample positions stay among
  the new ones.
- `shader_tree_get` leaves `effect` out for groups and materials, where it
  repeated the tag.
- Left as they are: Refractive Index starts at 1, Bump at 5 mm, a new texture
  at 1 m and the starting light and sky (starting values); `render`'s
  `renderer` stays headless only.
- Questions: docs/questions/materials-findings-2026-12-24.md.
- Not hand-checked.
