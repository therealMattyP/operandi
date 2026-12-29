# Normals in exported files

Measured 2026-12-24 on 1 m boxes, by script, reading the files directly.

- **EXN-Q01 (answered, built).** OBJ and Alembic hold a normal per polygon
  corner. Hard edges show only there: no smoothing angle or group is stored.
  A box is flat at a smoothing angle of 40 or 89 and fully smooth at 91; at
  Smoothing 0% it is flat. Smoothing groups and edges set hard count. A
  material border alone makes no hard edge.
- **EXN-Q02 (answered, not built).** At Smoothing 50% the normals are written
  0.89 long. Ours always have length 1.
- **EXN-Q03 (answered, waits for MLF-Q02).** With two materials, the one on
  the mesh's first polygon sets the angle for the whole mesh, unlike in a
  render. Ours has one rule for the scene, so this can't show yet.
- **EXN-Q04 (answered, not built).** Alembic writes a Catmull-Clark mesh as a
  subdivision surface with its creases and no normals. Ours writes the cage as
  plain polygons, without normals too.
- **EXN-Q05 (not measured).** The normals of a smoothed mesh in OBJ. Ours
  writes none, as before.
