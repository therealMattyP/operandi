## Build log

- World items: one general scene item for every solver kind on the common
  interface (`physics/physics_world.rs`, `PhysicsData::World`: kind,
  enabled, solver, links, settings as JSON), one scene file feature for all
  kinds (`scene-features/world_items.feature`), and one line per kind in
  `physics/physics_world_kinds.rs` (label, whether it takes the item's
  mesh, defaults, an optional hook for scene data elsewhere).
  `physics_world_adapter.rs` hands each enabled item to its solver as an
  `ItemDesc` (settings, world matrix and bounds, mesh, links with their
  body id, mesh and motion over the run, extra). `physics_world_shown.rs`
  shows a world's points in place of the item's mesh, its own mesh, or its
  values on a linked item's mesh as weight maps.
  `operandi.physics.world.add` / `.set`, one undo step each; the physics
  query lists them. `Editor::physics_world_frame` reads a cached frame.
- No kind ships yet: tests use `test_drip` (`operandi-physics`
  `test_worlds.rs`, feature `test-worlds`, a core dev-dependency).
  Not built: a panel in the app (each kind brings its own for now).
