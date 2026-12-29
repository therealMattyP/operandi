## What's new

- **Kits can see more of what you see.** A kit can now read the render
  settings and render outputs, how far a render is, the picked weight, morph,
  color and UV maps, the selected Shader Tree rows and Schematic nodes, the
  item groups with the picked one, and the paint brush's settings.

## Build log

- Fills reading gaps of docs/KITS.md "Kit sight":
  `operandi.render_settings_get`, `render_outputs_get` (the MCP bridge's),
  `vertex_maps` (core `operandi.vertexMap.query`), `shader_selection`,
  `node_selection`, `item_groups`, `paint`, `render_status` (app only,
  `commands/window_state.rs`). Reading only: no new event, nothing new to
  set. Tests: `window_state_tests.rs`, `the_picked_vertex_maps_are_read`,
  `a_script_reads_the_render_settings_and_outputs`.
