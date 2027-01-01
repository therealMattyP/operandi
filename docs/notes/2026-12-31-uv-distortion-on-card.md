## What's new

- With **UV Distortion** showing, moving points or UVs is faster on big meshes: only
  the part you change and the colors go to the graphics card, not the whole mesh.

## Build log

- A polygon's distortion color compares it with the whole map, so any edit can recolor
  every polygon, and each step of a drag built the whole mesh again. The mesh being
  edited now names its polygons in its corners' distortion tint, and the graphics card
  looks the colors up in a third list, four bytes a polygon
  (`gpu_scene/looked_up_distortion.rs`, `gpu/point_values.rs`). It builds on the lists
  for Show Weightmaps and the Vertex Map style (branch vertex-map-on-card).
- The first step of an edit still builds the mesh once. A mesh nobody edits carries its
  colors as before, and so does one with more than 16.7 million polygons.
- The colors themselves are the same, worked out on every core and without copying the
  map's rows (`uv_view.rs` `polygon_distortion`).
- Editing weights with UV Distortion on at the same time still builds the mesh again:
  a corner has no room for both numbers.
- `looked_up_distortion_tests.rs` compares the pictures. No guide change needed.
