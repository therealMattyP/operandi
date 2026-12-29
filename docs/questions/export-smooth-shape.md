# Exporting smoothed meshes

Measured 2026-12-24 on a 1 m cube of 6 polygons, both kinds of smoothing.

- **ESS-Q01 (answered).** STL holds the smooth shape at the render level (the
  view level changes nothing); no setting found. OBJ, FBX, Alembic, glTF, USD
  and VideoScape hold the cage. Built.
- **ESS-Q02 (no reference).** There is no PLY or 3MF export to compare with.
  Ours: 3MF smooth like STL, as both are for 3D printing; PLY the cage like
  OBJ.
- **ESS-Q03 (answered, not built).** FBX marks a Catmull-Clark mesh as a
  subdivision surface with its levels, and Alembic marks both kinds. Ours
  write plain polygons.
