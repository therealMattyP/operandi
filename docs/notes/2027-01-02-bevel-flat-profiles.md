## What's new

- **Edge Bevel** with a **Profile** works on a flat wall: a half circle or a
  step now stands out of it, as with Edge Chamfer. It used to come out flat.

## Build log

- `edge_chamfer_profile.rs` `on_flat_wall`: Edge Chamfer's layout (CPF-01..30)
  when every selected edge is flat. The Mesh Stack step is unchanged. Open
  question: CPF-Q04 in `docs/questions/edge-chamfer-profile.md`.
- To try by hand: a cube with 2 segments up, the loop round its middle, Edge
  Bevel, Inset 0.1, Profile Step: a raised band.
