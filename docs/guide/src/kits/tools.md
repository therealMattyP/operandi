<!-- help-ids: ; template: concept ; since: 0.1.1 -->
# Modeling tools

A kit can add a modeling tool that works like Operandi's own: you pick it,
drag in the 3D view or pull its handles, change its values in **Tool
Properties**, and drop it. The kit writes one function, in Python or
[in C or C++](native-tools.md). Operandi does
the rest: the drags, the handles, the live result, undo, **Apply** and
cancel.

The function gets the mesh as it was when the tool started, and the tool's
values. It never sees the mouse. That is why the same function can also be a
[Mesh Stack](mesh-operations.md) step and something a script runs. A tool
that has to know where you click is made
[a little differently](click-tools.md).

Tools need `api_version = 4`, and their code runs in the kit's own program
([API 4 worker kits](api4-contract.md#bundle-a-python-callback)).

## A small tool

`kit.toml`:

```toml
[kit]
id = "lifter"
name = "Lifter"
version = "1.0.0"
api_version = 4
licence = "MIT"

[runtime]
python = "lifter.py"

[[tool]]
id = "lift"
label = "Lift"
hint = "Moves the selected polygons up"
takes = "polygons"
layers = ["falloff"]
evaluate = "lift"

[[tool.field]]
key = "height"
kind = "distance"
default = 0.0
haul = "left-y"

[[tool.handle]]
kind = "arrow"
field = "height"
axis = "y"
anchor = "selection"
```

`lifter.py`:

```python
def lift(mesh, values, context):
    chosen = mesh.selected
    if chosen is None:
        chosen = range(len(mesh.polygons))
    for point in {p for polygon in chosen for p in mesh.polygons[polygon]}:
        weight = 1.0 if mesh.falloff is None else mesh.falloff[point]
        x, y, z = mesh.points[point]
        mesh.points[point] = (x, y + values["height"] * weight, z)
```

With the kit on, **Lift** is in the **Kits** menu under the kit's name.
Select a polygon, pick **Lift** and drag up.

[`panel_press`](https://github.com/operandi3d/operandi/tree/main/examples/kits/panel_press)
is a bigger example. It gives each polygon a border and moves and turns its
middle. Run its `package.py` to make a folder you can install.

## The `[[tool]]` table

| Field | Required | What it does |
|---|---|---|
| `id` | yes | Lower-case letters, digits and `_`. The tool's name in commands is `kit.<kit id>.<id>`. |
| `label` | yes | Its name on buttons and in the menu, 64 characters at most. |
| `hint` | no | A sentence of help, shown as a tooltip. |
| `icon` | no | A square `.png`, `.jpg` or `.svg` picture in the kit's folder. Buttons that start the tool show it when they have no icon of their own. In a pie, name it with `iconFile`. |
| `evaluate` | yes | The function in the kit's Python file, or `op_mesh_evaluate_<name>` in its [compiled library](native-tools.md). |
| `takes` | no | `"points"`, `"edges"` or `"polygons"`: what it works on. A selection of another kind is converted. Without it the function gets whatever is selected. |
| `modes` | no | The selection modes it starts in: a list of `"vertex"`, `"edge"`, `"polygon"` and `"item"`. Without it, the mode that fits `takes`. |
| `start` | no | `"live"` (default) shows its result at once. `"click"` waits for a click in the view first. |
| `layers` | no | What it uses: any of `"action_center"`, `"falloff"`, `"symmetry"` and `"snapping"`. |
| `time` | no | `true` when the result depends on the scene time. |
| `meshop` | no | `true` also offers the same function as a Mesh Stack step. Its `id` can then only have letters and digits. |
| `folder` | no | That step's folder in **Add Operator**. Default `Kits`. |

### `[[tool.field]]`

One table per value. The fields are the ones every kit value has
([field kinds](manifest.md#field-kinds)), except that a tool can't link to
other items. `label` can be left out: `corner_radius` then shows as **Corner
Radius**. There is one more:

| Field | What it does |
|---|---|
| `haul` | The drag that changes it: `left`, `middle` or `right`, then `-x` (sideways) or `-y` (up and down), such as `"left-x"`. Each drag can set one value, and only a number. |

Values with a drag or a handle go back to their default each time you pick
the tool. The others stay as you last used them.

### `[[tool.handle]]`

| Field | Required | What it does |
|---|---|---|
| `kind` | yes | See below. |
| `field` | yes | The value it changes. `fields`, a list, for a kind that changes more than one. |
| `anchor` | no | `"action_center"` (default) puts it at the Action Center, along its axes. This needs that layer. `"selection"` puts it in the middle of the selection, along the item's axes. |
| `axis` | no | `"x"`, `"y"`, `"z"` or `"normal"` (default), the way the selection faces. When the selection faces no way at all, that is Y. |

| Kind | Changes | Looks like |
|---|---|---|
| `arrow` | A distance along the axis | An arrow |
| `distance` | A distance along the axis | A measured line |
| `plane` | Two distances, across the axis | A small square |
| `point` | Three distances, along X, Y and Z | A point |
| `ring` | An angle around the axis | A ring |

With the `"snapping"` layer, `arrow`, `distance`, `plane` and `point` handles
snap.

## The function

`evaluate(mesh, values, context)` changes the mesh and returns nothing, or
returns a mesh. [Whole meshes](mesh-packet.md) has everything a mesh holds.

- `mesh` is always the mesh from **before** the tool, not the last result.
  Work out the whole result every time.
- `mesh.selected` is what to work on. `None` means nothing is selected, and
  a tool then works on the whole mesh.
- `mesh.falloff` is a weight per point. Your function applies it.
- `mesh.mirror_points` has, for each point, the number of the point on the
  other side, or `None`. The whole attribute is `None` while **Symmetry** is
  off. Operandi doesn't mirror your result for you.
- Set `mesh.selected` to choose what is selected afterwards. Leave it alone,
  and what came from the selected points, edges or polygons is selected.

`values` holds the values by `key`: distances in meters, angles in radians,
percentages as fractions (`0.5`), a choice as its place in `choices`.
Distances are in the item's own space, like the points, so on an item scaled
to 200% a drag of 1 m in the view gives 0.5.

`context` holds:

| Attribute | Holds |
|---|---|
| `action_center` | `position` and three `axes`, or `None` without that layer |
| `symmetry` | The mirror plane: `normal`, `offset` and `mirror(point)`, or `None` |
| `time` | The scene time in seconds, or `None` without `time = true` |

If the function raises an error, the message shows in the status bar and the
mesh keeps its last good result.

At their defaults, most tools should change nothing. Return early when a
value of zero would make polygons with no area: Operandi refuses a mesh with
those.

## What Operandi does for you

- **Speed.** Operandi never waits for your function while someone drags. It
  sends the newest values, shows the result when it comes, and skips the
  values in between. The mesh is sent once, when the tool starts.
- **Drop and Apply** do wait, so the last change is never lost.
- **Undo.** The whole use of the tool is one undo step. Undo and redo work
  with the kit turned off.
- **Cancel** puts the mesh back.

## How big a mesh stays smooth

Your function's own time decides it. These are plain Python functions on a
small 4-core computer, from new values to a finished mesh, without drawing:

| The function | Selected | Mesh | Time |
|---|---|---|---|
| Moves points | 1,000 polygons | 10,000 polygons | 3 ms |
| Moves points | 10,000 polygons | 100,000 polygons | 30 ms |
| Moves points | 100,000 polygons | 1,000,000 polygons | 0.3 s |
| Adds polygons | 100 polygons | 10,000 polygons | 25 ms |
| Adds polygons | 1,000 polygons | 10,000 polygons | 0.1 s |
| Adds polygons | 100 polygons | 1,000,000 polygons | 1.8 s |

Up to about 50 ms feels live. Above that the drag itself stays smooth and
the result follows behind. To go faster, change `mesh.points` as an array
([big meshes](mesh-packet.md#big-meshes)) and work out each new point once.

## Start it from somewhere else

| From | How |
|---|---|
| A menu entry, button or key of your kit | `tool.set kit.lifter.lift on` |
| A script or a command | `tool.set kit.lifter.lift on`, then `tool.attr kit.lifter.lift height 20cm`, then `tool.apply` |
| An AI assistant | `tool_run` with `"tool": "kit.lifter.lift"` and its values in `params` |

A tool that one of your own `[[menu]]` lines starts isn't added to the
**Kits** menu a second time.

## Not yet

- A tool in [C or C++](native-tools.md) is experimental: its header may
  change until it is declared stable, and a kit built on it may need
  building again. Tools that react to clicks need Python.
