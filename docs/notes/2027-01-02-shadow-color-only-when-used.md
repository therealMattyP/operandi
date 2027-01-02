## What's new

- A light's **Shadow Color** shows when the **Renderer** you picked can use it. With Cycles the row isn't there yet.

## Build log

- Follows PR #3292 (UIC-117: what isn't built is left out). A kit renderer says `uses = ["shadow_color"]`, in its manifest or its helper's list, as it does for Transparent Background (`kit_render.rs` `USABLE_ROWS`, `camera_light_ui.rs` `shadow_color_row`). The value is still saved, keyed, imported and in both snapshots whatever the renderer.
- Tests: `shadow_color_shows_for_a_renderer_that_uses_it`, `tier3_light_rows`, `a_command_stands_in_for_the_helper`.
- Not built: Shadow Color in Cycles; once it is, Cycles shows the row too. The Channels list still lists `shadowColor`, as it does every light channel.
