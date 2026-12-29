<!-- help-ids: ; template: reference ; since: 0.1.1 -->
# Whole meshes

`operandi.Mesh` is a whole mesh in Python: points, polygons, materials,
parts, UVs, weights, colors, morphs and edge weights. A kit gets one in
three places:

| Where | How |
|---|---|
| A step in the **Mesh Stack** | A `[[meshop]]` with `effect = "mesh"` (API 4) or `data = "full"` (API 2 and 3). See [mesh operations](mesh-operations.md#steps-that-get-the-whole-mesh). |
| A modeling tool | A `[[tool]]` (API 4). See [modeling tools](tools.md). |
| A falloff | A `[[falloff]]` (API 4). It reads the mesh and answers weights. See [falloffs](falloffs.md). |
| A command, a timer or a script | `operandi.mesh_read()` and `operandi.mesh_write(mesh)` |

One rule holds everywhere: **what you leave alone stays as it is.** Change
a map and it is replaced. Delete a map and it is removed.

## Change a mesh from a command

```python
import operandi


def raise_up():
    mesh = operandi.mesh_read()
    mesh.points = [(x, y + 1.0, z) for x, y, z in mesh.points]
    operandi.mesh_write(mesh)
```

- `mesh_read(item)` reads a mesh item; without `item`, the active one.
- `mesh_write(mesh)` puts it back on the item it came from, as one undo
  step. `mesh_write(mesh, item)` puts it on another item.
- If the item changed after you read it, the write is refused, so nobody's
  work is overwritten. Read it again.
- After a write that kept the same polygons you can change the mesh and
  write it again. After adding or deleting polygons or points, read it
  again.
- `mesh_write` returns a list of sentences about data that couldn't follow.
  It is usually empty.

`mesh_read` can also give a mesh as it looks, instead of as it is edited.
To write one of these, name the item to put it on.

| Option | Gives |
|---|---|
| `evaluated=True` | The result of its Mesh Stack |
| `subdivided=True`, or a level from 0 to 6 | The smooth surface. `mesh.cage_polygons` says which polygon each one came from. |
| `world=True` | Positions in the world instead of in the item |

## What a mesh holds

| Attribute | Holds |
|---|---|
| `points` | `(x, y, z)` per point, in meters |
| `polygons` | A tuple of point numbers per polygon, counting from 0 |
| `materials`, `parts` | A name per polygon. A part can be `None`. |
| `kinds` | `"face"`, `"subdiv"`, `"catmull_clark"`, `"patch"`, `"line"`, `"curve"`, `"bspline"`, `"bezier"` or the last four with `closed_` in front, per polygon |
| `smooth` | `True` or `False` per polygon |
| `uvs` | `mesh.uvs["Texture"][polygon]` is a tuple with `(u, v)`, or `None`, for each corner |
| `weights`, `corner_weights` | `mesh.weights["Bend"][point]` is a number; by corner it works like `uvs` |
| `colors`, `corner_colors` | The same with `(r, g, b, a)`. You can give three numbers. |
| `morphs` | `mesh.morphs["Smile"][point]` is an `(x, y, z)` offset. When the map's `absolute` is `True` it is a position. |
| `creases` | `{(point, point): edge weight}` |
| `rotations`, `scales`, `members` | `{point: value}`, what a Replicator reads from its points |

A point map has values only at some points. `mesh.weights["Bend"].get(7)`
is `None` when point 7 has none.

Operandi also tells you these. Changing them does nothing:

| Attribute | Holds |
|---|---|
| `selected` | What a step or a tool should work on, or `None` for the whole mesh. A tool can set it, to choose what is selected afterwards. |
| `selected_element` | `"polygon"`, `"point"` or `"edge"`: what the numbers in `selected` count. An edge is a pair of points. |
| `falloff` | A weight from 0 to 1 per point, or `None` for 1 everywhere |
| `mirror_points` | For a tool that uses Symmetry: the point on the other side, or `None`, per point |
| `inputs` | A step's linked items, each a mesh in this item's space |
| `current_uvs` | The name of the selected UV map |
| `item`, `name`, `world` | The item, its name and its place: the X, Y and Z axes and the position (`world[3]`), four numbers each |

## Change the polygons

Change `mesh.polygons` like a list. Materials, parts and corner maps stay
with their own polygons.

```python
top = mesh.add_point((0.0, 2.0, 0.0))
del mesh.polygons[0]
mesh.add_polygon((0, 1, top), material="Canvas")
```

A new polygon gets the mesh's first material, no part, and no UVs, unless
you give them.

If you delete or reorder **points**, or replace all the polygons at once,
say where each one came from, so maps and selection sets can follow:

```python
keep = [n for n, p in enumerate(mesh.points) if p[1] >= 0.0]
new = {old: n for n, old in enumerate(keep)}
mesh.points = [mesh.points[n] for n in keep]
mesh.source_points = keep
mesh.polygons = [
    [new[p] for p in polygon]
    for polygon in mesh.polygons
    if all(p in new for p in polygon)
]
```

`source_points` has the old number for each point, or `None` for a new one.
`source_polygons` does the same for polygons. You can leave
`source_polygons` out: Operandi then finds each polygon by its points.

## Make a mesh from nothing

```python
mesh = operandi.Mesh(
    [(0, 0, 0), (1, 0, 0), (0, 1, 0)],
    [(0, 1, 2)],
    materials=["Tin"],
    uvs={"Texture": [((0, 0), (1, 0), (0, 1))]},
)
operandi.mesh_write(mesh, item)
```

This replaces everything on the item, maps included.

## Big meshes

Plain Python is fine for thousands of points. For millions, use NumPy.
Nothing is copied until you change it:

```python
import numpy

points = numpy.asarray(mesh.points)  # one row per point
mesh.points = points + (0.0, 1.0, 0.0)
mesh.weights["Height"] = points[:, 1]
```

- Arrays you get are read-only. Assign a new one.
- `mesh.polygons.offsets` and `mesh.polygons.corners` are the polygons as
  two flat lists: polygon `i` has `corners[offsets[i]:offsets[i + 1]]`.
  `mesh.set_polygons(offsets, corners)` takes them.
- `numpy.asarray(mesh.uvs["Texture"])` has a row per corner, in the order
  of `corners`. `mesh.uvs["Texture"].present` says which corners have a
  value.
- Without NumPy, `mesh.points.data` is the same numbers as a flat
  `memoryview`.

Operandi's own Python doesn't include NumPy. An [API 4
kit](packaging.md) can bring it as a wheel.

## The bytes

You only need this to read a mesh without Python. The layout is a header, a
table with one 64-byte entry per stream, and the streams. All numbers are
little-endian and every stream starts at a multiple of 8. The exact fields
and stream numbers are in
[`mesh_packet.rs`](https://github.com/operandi3d/operandi/blob/main/crates/operandi-kit-api/src/mesh_packet.rs)
and, for C and C++, in
[`operandi_mesh_packet.h`](https://github.com/operandi3d/operandi/blob/main/crates/operandi-kit-api/include/operandi_mesh_packet.h),
both under the MIT license. [Tools in C or C++](native-tools.md) shows how
a compiled kit reads and writes one.

- Each entry says which mesh it is for (0 is the main one, then the linked
  items), what it is, whether it has a row per point, polygon, corner or
  edge, its name, and whether some rows have no value.
- In an answer, an entry marked **keep** has no data: it means "as it was".
  The answer must carry the `basis` number of the packet it answers.
- A map that isn't in the answer is removed.
- A reader skips streams it doesn't know. Operandi refuses an answer with
  one, so nothing is lost quietly.
