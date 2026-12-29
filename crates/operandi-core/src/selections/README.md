# `selections/`: selection, sets, locks and hides (core)

What a viewport click does to the selection, the Select tab tools (loops,
More/Less, Between, Shortest Path, Coplanar ...), selection inference
(starting a point tool from a polygon selection), named selection sets,
tag selection modes (Material, Part, Smoothing Group, Set), multiple
active meshes, and geometry lock and quick hide.

## Start here

- `click_select.rs`: every selection click goes through here.
- `selection.rs`: selection-only operations.
- `selection_continuation.rs`, `selection_loop_extend.rs`,
  `selection_neighbour_loop.rs`, `selection_polygon_loop.rs`,
  `selection_walk.rs` (More on points and edges): More/Less,
  Between, Fill, growing a loop band, Next Loop, Polygon Loop.
- `select_tools.rs`, `select_conditional.rs`: the Select tab tools and
  conditional rules.
- `selection_inference.rs`: what a tool started in another mode infers.
- `borrowed_selection.rs`: one command on the converted selection, then the
  user's own back (Find's Convert To rows).
- `selection_sets.rs`, `tag_selection.rs`: sets and tag modes.
- `multi_active.rs`: every selected mesh item is active.
- `element_state.rs`: locks and hides.
- `mesh_picks.rs`: swap active and background meshes, pick the Nth mesh.
- `selection_symmetry.rs`, `mode_eligibility.rs`.

## Testing

`tests/select*.rs`, `selection_*.rs`, `parity_selection.rs`,
`lock_hide.rs`, `multi_active_*.rs`, `expand_selection_ops.rs`.

## Gotchas

- Connectivity is always topological, never by distance in space.
- Locked and hidden points don't move and can't be picked; every tool has
  to respect `element_state.rs`.
- Selection changes are recorded in the undo history (a run of them can
  fold into one step; see `history_settings.rs`).
