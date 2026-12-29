## What's new

- Simulated smoke and fire now show in Cycles renders, from F9 and from the
  MCP bridge. They were missing from every still while the viewport showed
  them.

## Build log

- A simulated Smoke Domain's volume has no file in the document; only the
  evaluated scene names its current frame (`physics_smoke::with_smoke`).
  Both render paths gave `Settings::add_scene_volumes` the document's scene,
  which left such volumes out. They now give it the evaluated one
  (`render/render_ui.rs`, `operandi-mcp/src/render.rs`). Test in both:
  `a_simulated_fire_is_in_the_render`.
