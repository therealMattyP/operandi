## What's new

- **Edge Bevel works on open edges.** An open edge (a polygon on one side
  only) grows a strip of new polygons, as it does with Edge Chamfer. Untick
  **Boundary Extend** to leave open edges alone and bevel the rest. Before,
  one open edge in the selection stopped the whole bevel.

## Build log

- `edge_bevel_tool` (`edges/edge_bevel.rs`) is what the tool calls;
  `edge_bevel_with` still refuses open edges, so Mesh Stack steps and Poly
  Haul are unchanged.
- Open question: `docs/questions/edge-bevel-open-edges.md`.
- To try by hand: on a plane, select the border, Edge Bevel, Inset 0.1: a strip
  grows all round with joined corners. Untick Boundary Extend: it goes.
