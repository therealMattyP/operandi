<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Mesh operations from a kit

A kit (API 2) can add operations to the **Mesh Stack**. The person adds
one with **Add Operator**, changes its values in **Properties**, reorders
it, and turns it off again, like the ones Operandi comes with. [Tutorial
3](mesh-operation-tutorial.md) builds two; this page is the reference.

## The `[[meshop]]` table

```toml
[kit]
id = "cables"
name = "Cables"
version = "1.0.0"
api_version = 2
licence = "MIT"

[python]

[[meshop]]
name = "cable"
label = "Cable"
folder = "Create"
selection = false
time = false

[[meshop.field]]
key = "radius"
label = "Radius"
kind = "distance"
default = 0.01
hint = "Half the cable's thickness."
```

| Field | Required | What it does |
|---|---|---|
| `name` | yes | Letters and digits, starting lower case. The operation's type is `<kit id>.<name>.item`. |
| `label` | yes | Its name in **Add Operator** and the Mesh Stack. |
| `folder` | no | Its folder in **Add Operator**; `/` makes subfolders. Default `Kits`. |
| `function` | no | The Python function, if it isn't named like `name`. |
| `selection` | no | `true` gives it a **Selection** input for polygons. |
| `time` | no | `true` when the result depends on the scene time. |
| `data` | no | `"full"` gives the function the whole mesh, maps included. See [below](#steps-that-get-the-whole-mesh). |
| `[[meshop.field]]` | no | Its values, one table each. See [field kinds](manifest.md#field-kinds). |

The kit needs a `[python]` table. A script adds the operation with
`meshop.create type:cables.cable.item`.

## The function

```python
def cable(mesh, values, time):
    return {"points": mesh["points"], "polygons": mesh["polygons"]}
```

| Argument | Holds |
|---|---|
| `mesh["points"]` | `(x, y, z)` per point, in meters, in the item's own space, Y up. |
| `mesh["polygons"]` | A list of point numbers per polygon, counting from 0. |
| `mesh["selection"]` | The picked polygons, or `None` when nothing limits it. |
| `mesh["links"]` | One entry per item picked in an `item` or `items` field: `item`, `name`, `points`, `polygons`. The points are already in this item's space. |
| `values` | The fields, by key. Angles are in radians, percentages are fractions (50% is 0.5), a choice is its place in the list from 0. |
| `time` | The scene time in seconds. |

Return a dictionary with `points` and `polygons`.

## Rules

- The function gets data and returns data. It must not call `operandi`:
  Operandi may run it in the background, at any moment.
- The same input must give the same result. For randomness, use
  `random.Random(seed)` with a **Seed** field.
- It runs again when its input, a value or a linked item changes, and
  with `time = true` when the time does.

## Steps that get the whole mesh

With `data = "full"` in the table, `mesh` is an
[`operandi.Mesh`](mesh-packet.md) with every map, and whatever the function
leaves alone stays as it is.

```toml
[[meshop]]
name = "inflate"
label = "Inflate"
data = "full"

[[meshop.field]]
key = "height"
label = "Height"
kind = "distance"
default = 0.1
```

```python
def inflate(mesh, values, time):
    for point, weight in mesh.weights["Bend"].items():
        x, y, z = mesh.points[point]
        mesh.points[point] = (x, y + weight * values["height"], z)
```

- Change the mesh you get and return nothing, or return a mesh. A
  dictionary such as `{"points": ...}` changes only what is in it.
- The step gets a **Falloffs** row. The weight per point is in
  `mesh.falloff`; the function applies it.
- `mesh.inputs` are the linked items, whole as well.

A [modeling tool](tools.md) with `meshop = true` is a step like this
as well, with one function for both.

An API 4 kit writes `callback` and `effect = "mesh"` instead, and its
function runs in the kit's own program, so a slow one doesn't hold up
anything else in Python:

```toml
[[meshop]]
name = "inflate"
label = "Inflate"
callback = "inflate"
effect = "mesh"
```

```python
def inflate(mesh, values, context):
    ...
```

The function can also be compiled: see [tools in C or C++](native-tools.md).

`context.time` is the scene time in seconds, or `None` without
`time = true`. A step that takes longer than 10 seconds is stopped; a mesh
over 4 MB gets a second more for every 4 MB.

A kit can also decide *where* a step works, with a rule for its
**Selection**: see [selection steps](selection-steps.md).

## What is kept and what is lost

Without `data = "full"`:

| In the mesh | After a kit operation |
|---|---|
| Points and polygons | What the function returns |
| Materials | Every polygon gets the first material of the mesh that came in |
| Parts | Lost |
| UV, weight, color, morph and other vertex maps | Lost |

Put such an operation before the ones that add UVs and materials.

An [API 4 worker kit](api4-contract.md#run-a-mesh-stack-callback) can
also offer an operation that only moves points and keeps everything else.

## When it fails

If the function raises an error, returns something that isn't a mesh, or
the kit is off, the mesh passes through unchanged and the operation shows
the reason. A scene that uses the operation opens without the kit, keeps
the values, and works again once the kit is on.
