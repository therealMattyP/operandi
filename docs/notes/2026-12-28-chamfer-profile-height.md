## What's new

- Edge Chamfer with a profile now works on a flat wall too: a bead around a
  cylinder stands out instead of staying flat. The profile keeps its own
  proportions and its own points, whatever the angle of the edge.

## Build log

- #2652, measured rules CPF-01..30 (`edges/edge_chamfer_profile.rs`): the
  height goes by the strip's width toward the side the polygons face, not by
  the corner between the two sides, which a flat wall doesn't have. Segments
  does nothing with a profile (CPF-12), and Edge Shape Square and Sharp ignore
  it (CPF-13), so the panel greys those rows. Edge Bevel is unchanged.
- Deliberate difference CPF-24 and the open points:
  `docs/questions/edge-chamfer-profile.md`. Tests:
  `tests/edge_chamfer_profile.rs`. Not hand-checked.
