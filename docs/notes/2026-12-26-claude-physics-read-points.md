## What's new

- Scripts and the MCP bridge can read where a simulation's particles, sand
  or liquid are at any frame, with their values:
  `operandi.physics.points item:<id> frame:<n>` gives how many there are,
  their box, average place and speed, each value's range and average, and
  the points themselves (`every:` and `limit:` keep the answer short).
- `operandi.physics.rules item:<id>` lists the simulation rules that change
  one item.
- A Smoke Domain's bounds (in `scene_info`, and for `viewport_capture`'s
  `frame_item`) are now the box it simulates, so framing a domain shows the
  whole box instead of cutting it off.

## Build log

- Gaps found while checking the waterfall test scene through the MCP
  bridge. `physics/physics_points_commands.rs` (both queries; the points
  come from `Editor::physics_points_at`, as the viewport shows them, world
  space). `SmokeDomain::world_box`, used by `operandi-mcp`'s
  `item_bounds::world_bounds`.
- Tests: `physics_continua::points_and_rules_read_one_simulated_item`,
  `scene_info_bounds::a_smoke_domain_reports_its_box`.
- Not checked in the app by hand. Rotated Smoke Domains: the box follows
  the simulation, which ignores rotation. Cloth and rigid bodies aren't
  read by `physics.points` (they aren't points in the cache); `mesh_get`
  and `operandi.physics.query` cover them.
