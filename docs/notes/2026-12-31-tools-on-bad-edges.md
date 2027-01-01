## What's new

- **Mirror**, **Clone**, **Array**, **Radial Array** and **Copy** work on
  meshes with modelling errors, such as an edge three polygons share or a
  polygon facing the wrong way. They used to stop with "Nonmanifold edge or
  inconsistent winding".
- **Merge Vertices** on those tools always joins the copies, even where that
  puts three or more polygons on one edge. It used to refuse.

## Build log

- #3109: a copy forgot its source's bad edges, then failed its own check
  (MC-Q4), and a mirrored copy recorded them the wrong way round.
  `Mesh::keep_bad_edges_of` lets an edit keep the bad edges its source had
  and refuses new ones; used by `clipboard::subset` and the weld, and
  `duplicate::transformed_copy` records the turned edges again. The copies'
  Merge Vertices keeps new bad edges (`weld_copies`, BED-03/04); every other
  weld still refuses them. The clean-up of polygons on top of each other
  (MR-43) stays: our own rule. Tests: `bad_edges.rs`, six of them against
  measured counts. Not hand-checked. Bevel, Thicken, Edge Bevel, Edge
  Extrude, Vertex Bevel and Merge Vertices as a tool still refuse these
  meshes.
