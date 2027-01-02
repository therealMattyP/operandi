## What's new

- **Edge Bevel** has **Clean Shading**, off from the start: flat sides keep
  looking flat after a bevel, and only the bevel itself looks round.

## Build log

- `edges/edge_bevel_shading.rs`: our own, not the reference's. The corners
  along the bevel get normals in the mesh's normal map; the polygons a strip
  ends on keep their crease. Off by default because stored normals don't
  follow later edits. The tool only, not the Mesh Stack step. By script:
  `tool.attr edge.bevel cleanShading`.
- To try by hand: a cube, all edges, Edge Bevel, Segments 3, tick Clean
  Shading: the smears on the sides go.
