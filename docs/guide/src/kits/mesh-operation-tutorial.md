<!-- help-ids: ; template: tutorial ; since: 0.1.0 -->
# Tutorial 3: your own mesh operation

## What you'll make

A kit called **Mesh Toys** with two operations for the **Mesh Stack**:
**Ripple**, which sends animated waves across a mesh, and **Spikes**,
which turns polygons into pyramids. Both stay adjustable after you add
them, like any other operation. It takes about twenty minutes.

The finished kit is
[`examples/kits/mesh_toys`](https://github.com/operandi3d/operandi/tree/main/examples/kits/mesh_toys).

If you only want one operation in one scene, a
[Python Mesh Op](../scripting/python-mesh-op.md) needs no kit. A kit is
for operations you want in every scene, or want to share.

## Stage 1: Ripple

1. Make the folders `mesh_toys/python/mesh_toys` in the **Kits** folder.
2. Put this in `mesh_toys/kit.toml`:

```toml
[kit]
id = "mesh_toys"
name = "Mesh Toys"
version = "1.0.0"
api_version = 2
licence = "MIT"
authors = ["Operandi contributors"]
description = "Tutorial kit: two Mesh Stack operations, Ripple and Spikes."

[python]

[[meshop]]
name = "ripple"
label = "Ripple"
folder = "Mesh Toys"
time = true

[[meshop.field]]
key = "height"
label = "Height"
kind = "distance"
default = 0.1

[[meshop.field]]
key = "length"
label = "Wave Length"
kind = "distance"
default = 0.5

[[meshop.field]]
key = "speed"
label = "Speed"
kind = "number"
default = 1.0
```

3. Put this in `mesh_toys/python/mesh_toys/__init__.py`:

```python
"""Mesh Toys: two mesh operations. Each function gets plain data and
returns plain data; it must not call Operandi."""
import math


def ripple(mesh, values, time):
    """Waves spreading out from the item's center. Moves points only."""
    height = values["height"]
    length = max(values["length"], 1e-6)
    points = []
    for x, y, z in mesh["points"]:
        phase = math.hypot(x, z) / length - values["speed"] * time
        points.append((x, y + height * math.sin(2 * math.pi * phase), z))
    return {"points": points, "polygons": mesh["polygons"]}
```

4. **Reload** in the Kit Manager and turn the kit on.
5. Add a mesh with plenty of polygons, such as a plane with 40 segments
   each way, and select its item.
6. In the **Mesh Stack**, click **Add Operator** and choose
   **Mesh Toys > Ripple**.
7. Drag **Height** in **Properties**, then play the timeline.

How it works:

- The function gets three things. `mesh` is the mesh so far, `values`
  holds the numbers from **Properties**, and `time` is the scene time in
  seconds.
- `mesh["points"]` is a list of `(x, y, z)` in meters, with Y up.
- It returns a dictionary with the new points and polygons. Ripple only
  moves points, so it hands the polygons back as they came.
- `time = true` in `kit.toml` tells Operandi to run it again when the time
  changes. Leave it out for an operation that doesn't move.

## Stage 2: Spikes

1. Add this to the end of `kit.toml`:

```toml
[[meshop]]
name = "spikes"
label = "Spikes"
folder = "Mesh Toys"
selection = true

[[meshop.field]]
key = "height"
label = "Height"
kind = "distance"
default = 0.2
```

2. Add this to the end of `__init__.py`:

```python
def spikes(mesh, values, time):
    """Replaces each picked polygon with a pyramid."""
    points = list(mesh["points"])
    picked = mesh["selection"]
    chosen = set(range(len(mesh["polygons"])) if picked is None else picked)
    polygons = []
    for index, polygon in enumerate(mesh["polygons"]):
        if index not in chosen:
            polygons.append(polygon)
            continue
        corners = [points[p] for p in polygon]
        center = [sum(axis) / len(corners) for axis in zip(*corners)]
        up = normal(corners)
        tip = len(points)
        points.append(tuple(c + n * values["height"] for c, n in zip(center, up)))
        for a, b in zip(polygon, polygon[1:] + polygon[:1]):
            polygons.append([a, b, tip])
    return {"points": points, "polygons": polygons}


def normal(corners):
    """The direction a polygon faces, as a vector of length 1."""
    x = y = z = 0.0
    for (ax, ay, az), (bx, by, bz) in zip(corners, corners[1:] + corners[:1]):
        x += (ay - by) * (az + bz)
        y += (az - bz) * (ax + bx)
        z += (ax - bx) * (ay + by)
    size = math.sqrt(x * x + y * y + z * z) or 1.0
    return (x / size, y / size, z / size)
```

3. **Reload**, and add **Mesh Toys > Spikes** to a mesh.

How it works:

- A polygon is a list of point numbers, counting from 0. Its front is the
  side its points run counterclockwise around.
- `selection = true` gives the operation a **Selection** input.
  `mesh["selection"]` is then the list of picked polygons, or `None` when
  nothing limits it, which here means every polygon.
- Each picked polygon gets a new point above its center and one triangle
  per edge.

## Two rules

**Work only from what you are given.** Operandi runs the function
whenever it needs the result, possibly in the background, so it must not
call `operandi`, read files or remember things between runs.

**Know what gets lost.** What the function returns has points and
polygons only. UV maps, weight maps, parts and other vertex maps don't
come through, and every polygon gets the first material of the mesh that
came in. Put these operations early in the stack, before UVs and
materials. [Mesh operations](mesh-operations.md) has the full list.

## What you learned

- `[[meshop]]` adds an operation to **Add Operator**, and each
  `[[meshop.field]]` is a row in **Properties**.
- The function takes a mesh and returns a mesh.

Next: [your own item, exported to a file](item-tutorial.md).
