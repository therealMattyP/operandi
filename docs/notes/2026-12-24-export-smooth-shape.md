## What's new

- STL and 3MF exports write smoothed meshes as the smooth shape you see. They
  used to come out as the rough, boxy shape.
- Other formats that hold plain polygons (OBJ, PLY, glTF, FBX, Alembic, GEO,
  SVG) still write the rough shape, and now say so. **Smooth Shape** under
  **Preferences > File I/O**, or `smooth:true` in a script, writes the smooth
  shape in all of them.

## Build log

- AI skills testing, fifth list, export bug 1 (branch export-smooth-shape).
  `interchange/smooth_shape.rs` swaps the export copy's smoothed meshes for
  `subdivision::freeze` at the render level; morphs are the difference of two
  frozen shapes.
- `IoOptions::smooth_shape` is `None` for each format's own default.
- docs/questions/export-smooth-shape.md has the measured rules.
- Not hand-checked.
