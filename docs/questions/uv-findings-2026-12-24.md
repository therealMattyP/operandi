# UV tools: questions from the AI skills testing (third list)

Measured 2026-12-24. Two pull requests build the answers.

- **UVF-Q01 (answered).** Pack UVs with several meshes sizes each in its own
  mesh's units; item scale doesn't count. Built.
- **UVF-Q02 (answered).** UV Relax, Spring, shrinks the whole island
  and doesn't scale it back to its old spread; Boundary Locked keeps the
  outline. Built. How far one iteration goes is fitted to the measured
  sizes (within 0.06 of a map from 10 to 50 iterations), not a measured rule.
- **UVF-Q03 (answered).** Radial Sweep with Sweep UVs set to V swaps U and V,
  which mirrors every polygon. Ours matches.
- **UVF-Q04 (answered).** Edge Bevel's new polygons fill the gap
  both faces give up; at a seam they stay joined to one face and may lie over
  a neighbour. Boolean's old faces keep their UVs; the cut walls carry the
  cutter's UVs from the map of the same name, or else the UVs of the hole's
  rims. The Mesh Stack steps
  give the same. Built. A map the target lacks is still
  brought along (the reference drops it), so nobody loses UVs. Open: a wall
  that ends inside the solid, and Boolean's Add and Union All.
- **UVF-Q05 (answered).** A cylinder's plain end caps have no area in a
  Cylindrical or Spherical projection. Ours matches.
- **UVF-Q06 (answered).** Curve Sweep always makes UVs, in the map
  its step names ("Texture" at first; none when empty). Built, except its last wall and last section,
  which jump back over the others in the reference; ours go on.
- **UVF-Q07 (answered).** Transform UV Map adds the offset,
  multiplies by tile round (0, 0) (0 counts as 1), then rotates. Tile W does
  nothing. Built.
- **UVF-Q08 (answered).** The Pack UVs step starts with Orient off and
  Direction Auto. Direction only matters with Orient on. Ours packs as Auto;
  the field is still to show.
