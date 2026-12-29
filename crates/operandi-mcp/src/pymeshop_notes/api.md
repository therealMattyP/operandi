# The Python Mesh Op script API

A script defines `run(mesh, channels)` at its top level. Operandi calls it
with the mesh below the op and the op's channels, and uses what it returns:

- a `Mesh`: it replaces the mesh below;
- `None`: the `mesh` it was given, with the script's edits.

Same polygons in the same order (only points moved) = a deformer: UVs,
maps, materials and everything else on the mesh stay, and falloffs under
the op fade the move.

## Mesh

| Name | What it is |
|---|---|
| `points` | list of `(x, y, z)`, metres, item space, Y up |
| `polygons` | list of point-index lists; the front is the side the points run anticlockwise round |
| `materials` | one material tag per polygon (`""` = the first input polygon's, or Default) |
| `parts` | one part name or `None` per polygon |
| `kinds` | one kind per polygon: `face`, `subdiv`, `catmull_clark`, `patch`, `line`, `curve`, `bspline`, `bezier`, and `closed_line`, `closed_curve`, ... |
| `weights` | `{map: {point: weight}}` (sparse) |
| `colors` | `{map: {point: (r, g, b, a)}}` (linear 0-1; `(r, g, b)` is taken too) |
| `morphs` | `{map: {point: (dx, dy, dz)}}` (relative offsets) |
| `uvs` | `{map: [per polygon: [(u, v) per corner] or None]}` |
| `creases` | `{(a, b): weight}` edge weights (subdivision creases), `a < b` |
| `rotations` | `{point: (x, y, z)}` per-point rotation for a Replicator (XYZ angles, radians, as item rotations) |
| `scales` | `{point: (x, y, z)}` per-point scale for a Replicator |
| `members` | `{point: index}` which of a Replicator's variants (or its prototype group's members) the copy on that point shows, 0 = the first; with the Replicator's Pick set to Point Map |
| `selected` | the polygons the op's Selection picked, or `None` (whole mesh); read only |
| `falloff` | a weight 0-1 per point from the op's Falloffs, or `None`; read only |

Methods: `Mesh()` (empty), `add_point(x, y, z)` / `add_point((x, y, z))`
and `add_polygon([i, j, k], material=None, kind="face", part=None)` return
the new index; `copy()`, `selection()` (selected polygons, or all),
`polygon_center(i)`, `polygon_normal(i)`, `point_normals()`, `lines()`
(the point lists of line and curve polygons; a closed one repeats its first
point).

## Other names

- `channels`: the op's user channels by name; vectors as `(x, y, z)`.
- `inputs`: a list of `Mesh`, one per item linked under the op's Inputs,
  each with `.name` and `.item`. Each is already moved into this item's
  space (the reading item's, not its own), and carries everything above
  (points, polygons, materials, parts, kinds, UVs, weights, colours,
  morphs, creases, rotations, scales) except `selected` and `falloff`,
  so `inputs[0].copy()` is a whole copy. `inputs[i].particles` is its
  points as particles (below).
- `particles` (also `particle_list`): the inputs that are point sources (a
  physics Particles item, or a mesh of points only), each a sequence of
  particles in this item's space. A particle is a dict: `pos` /
  `position`, `velocity` (m/s; 0 for a mesh), `id`, `size`, `scale`,
  `rotation` (XYZ angles, as `mesh.rotations` holds them), `orientation`
  (quaternion x, y, z, w), `matrix` (its axes, scaled, as rows) and every
  value the source carries (a Particles item's simulation values such as
  `age`; a mesh's weight maps). The sequence also has the columns as
  lists (`positions`, `velocities`, `ids`, `sizes`, `scales`,
  `rotations`, `orientations`, `values`), `.simulated`, `.name` and
  `.item`. A Particles item's particles are those at the current time.
- `scene_time`: the scene time in seconds (an op that reads it re-runs when
  the time changes).
- `history`: the scene at earlier frames (this item and watched items or
  channels), from a `# history:` / `# watch:` header; `None` without one.
- `state`, `state_reset`: a dict kept from the frame before, and whether
  it starts empty this frame. See the `motion` note.
- `print()`: shows on the op's row (`pymeshop_get` → `printed`). A
  failed run's error names its line in `error_line`, and `log` holds the
  newest 20 entries of the op's run log (`run`, `kind` printed or error,
  `text`, `line`, `repeats`; `runs` counts every run, `more` the entries
  left out), what printed before an error included.
- `math` is there without importing it.

## Point clouds for a Replicator

A Replicator puts a copy on every point of its Point Source, turned and
sized by the point's `rotations` and `scales`. A script that makes such a
cloud returns points only (no polygons) and fills those two maps; then set
the op's item as the Replicator's Point Source (Properties, or
`item.channel` on the Replicator). The Replicator reads the op's result,
so the copies follow when the script or a channel changes:

    def run(mesh, channels):
        out = Mesh()
        for i in range(channels["count"]):
            p = out.add_point(i * 0.5, 0.0, 0.0)
            out.rotations[p] = (0.0, i * 0.3, 0.0)
            out.scales[p] = (1.0, 1.0 + i * 0.1, 1.0)
        return out

A point without an entry keeps no turn and size 1. To choose what each
copy shows, give the Replicator several variants, set its Pick to Point
Map and write `out.members[p] = k` (variant k, 0 = the first in use);
points without an entry pick at random. From a plain Python
script (not a Mesh Op), `operandi.cloud_set` writes the same maps.

A map you leave as it was keeps the mesh's own data; one you change
replaces it; one you delete (`del mesh.weights["x"]`) is removed.
