## What's new

- **Transparent Background** can be used with a renderer from a kit, when that renderer supports it.

## Build log

- A kit renderer can say `uses = ["transparent_background"]`, in its manifest or its helper's list (branch
  kit-transparent-background). The row was always grey with a kit's renderer, though the snapshot already sent its
  value as `transparent_film`. `kits/kit_render.rs` `USABLE_ROWS`, `render/render_item_ui.rs` `cycles_row_unused`.
  Tests: `transparent_background_is_live_for_a_renderer_that_uses_it`, `a_command_stands_in_for_the_helper`,
  `a_helper_that_lists_renderers_gives_one_choice_each`. Transparent Glass and its Roughness Threshold aren't in the
  snapshot, so they stay Cycles' own. The hydra kit doesn't list it yet.
