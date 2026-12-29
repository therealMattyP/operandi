## What's new

- Adding or removing lights from a **Shader**'s light group refreshes the live picture, as it already does for a light's own linked group.

## Build log

- Follow-up to #2844: `linked_members_differ` in `render/preview.rs` also looks at the groups Shaders use. Test: `a_shader_s_light_group_edit_refreshes_the_picture`.
- Follow-up to #2843: the MCP `render` tool (`operandi-mcp/src/render.rs`) passes on a renderer kit's wish to displace surfaces itself. Covered in `tests/headless_render_kit.rs`. Neither hand-checked.
