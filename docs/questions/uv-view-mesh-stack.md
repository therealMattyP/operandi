# The UV view on a Mesh Stack's result (#3190)

- **MSU-Q01 (mostly answered 2027-01-01, MSU-24..29a).** The Freeform and
  Rectangle lassos work on a stack's result, on polygons, edges and points.
  Measured one at a time, not in every combination: Shift and Ctrl only with
  the Rectangle over polygons, a lower step only with the Rectangle, edges
  and points only with a plain freehand loop on the finished result. We
  apply the same rules to the combinations. Still open: the Circle and
  Ellipse styles, which select nothing there and say so (`uv_view.rs`).
  Also open: a loop that dips into a polygon or edge between its corners,
  with every corner inside. Ours leaves it out, as on the Base Mesh.
- **MSU-Q02 (open).** UV commands other than Move and Flip U were not checked
  on a stack's result. Select UV Border, Select Error UVs and Select Unmapped
  still read the Base Mesh there, as before. Move doesn't turn on there
  (MSU-30); the other UV tools still open, and their edits are refused.
