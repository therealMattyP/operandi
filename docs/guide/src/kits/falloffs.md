<!-- help-ids: ; template: concept ; since: 0.1.1 -->
# Falloffs

A falloff says how strongly each point follows a tool: 1 moves all the way, 0
stays put. A kit can add falloffs of its own. You write one function that
gives every point a weight. Your falloff then works everywhere Operandi's own
do: with **Move**, **Rotate**, **Bend** and other tools, mixed with other
falloffs, and on operations in the Mesh Stack.

This needs a kit with `api_version = 4` and a Python file
([API 4 worker kits](api4-contract.md)).

## A small falloff

`kit.toml`, after the `[kit]` and `[runtime]` tables:

```toml
[[falloff]]
id = "steps"
label = "Steps"
hint = "Full at the bottom, none at the top, in even steps"
weights = "steps"

[[falloff.field]]
key = "height"
kind = "distance"
default = 1.0

[[falloff.field]]
key = "count"
kind = "count"
default = 4
min = 1
max = 100

[[falloff.handle]]
kind = "distance"
field = "height"
```

The Python file:

```python
def steps(mesh, values, context):
    height, count = values["height"], values["count"]
    weights = []
    for x, y, z in mesh.points:
        part = min(max(y / height, 0.0), 1.0) if height > 0.0 else 1.0
        weights.append(1.0 - round(part * count) / count)
    return weights
```

Two bigger examples:

- [`box_falloff`](https://github.com/operandi3d/operandi/tree/main/examples/kits/box_falloff)
  is full inside a box. You move and size the box in the 3D view.
- [`random_falloff`](https://github.com/operandi3d/operandi/tree/main/examples/kits/random_falloff)
  gives each element, piece or part a random weight. It is Yoshiaki
  Tazaki's RandomFalloff kit, brought over.

Run their `package.py` to make a folder you can install.

## Where people find it

- **The Falloff menu** on the mode bar lists it after Operandi's own, and
  **Add** in that menu puts it on top of the falloff in use.
- **Tool Properties** shows its values, with Mix Mode and, unless
  `space = "none"`, **Use World Transforms**.
- **The 3D view** shows its handles and tints the mesh by weight.
- **The Mesh Stack**: **(Add Falloff)** on an operation that moves points
  lists it under **New**.

The falloff pie that comes with Operandi has no empty place. To put your
falloff in a pie, bring a pie of your own
([Kit forms and keys](forms-and-keys.md#in-a-pie)) with this command:

```json
{ "command": "Falloff falloff.kit.my_kit.steps", "label": "Steps" }
```

## The `[[falloff]]` table

| Field | Required | What it does |
|---|---|---|
| `id` | yes | Lower-case letters, digits and `_`. The falloff's name in commands is `falloff.kit.<kit id>.<id>`. |
| `label` | yes | Its name in the menu, 64 characters at most. Tool Properties adds the word Falloff. |
| `hint` | no | A sentence of help, shown as a tooltip. |
| `weights` | yes | The function in the kit's Python file. |
| `space` | no | Where the points are. `"item"` (default) is the mesh as it was modeled, moved to where the item stands; the item's rotation and scale don't count. `"world"` is the world. People can switch between the two with **Use World Transforms**. `"none"` is for weights that don't depend on where points are: there is no switch, and moving an item doesn't call the function again. |
| `signed` | no | `true` lets weights go down to -1, which moves points the other way. |

### `[[falloff.field]]`

One table per value, 16 at most. The fields are the ones every kit value has
([field kinds](manifest.md#field-kinds)); `label` can be left out. A falloff
can hold `number`, `count`, `percent`, `distance`, `angle`, `check` and
`choice`. The keys `type`, `mix` and `world` are taken, because every falloff
has those.

### `[[falloff.handle]]`

| Field | Required | What it does |
|---|---|---|
| `kind` | yes | See below. |
| `field` | yes | The distance it changes. `fields`, a list, for a kind that changes three. |
| `from` | no | A list of three distances: the place it is measured from. Without it, the falloff's own zero. |
| `axis` | no | For `distance`: `"x"`, `"y"` (default) or `"z"`. |
| `outline` | no | For `size`: `"box"` (default) or `"ellipsoid"`. |

| Kind | Changes | Looks like |
|---|---|---|
| `point` | Three distances: a place | A point that moves freely |
| `distance` | One distance along `axis` | A point on a line |
| `size` | Three distances: how far it reaches along X, Y and Z | A box or an ellipsoid with a point on each axis |

Give a `size` handle the `from` of a `point` handle's `fields`, and the
whole shape moves with the point. `box_falloff` does that.

## The function

`weights(mesh, values, context)` returns one number for each point of the
mesh, in the order of `mesh.points`: a list, an `array` or a NumPy array.

- `mesh` is a [whole mesh](mesh-packet.md). Its points are in the falloff's
  own space, so the function never has to think about where the item stands.
  On a Mesh Stack operation the falloff is an item of its own: moving,
  turning or scaling it does the same to the shape. Changing the mesh does
  nothing.
- `mesh.selected` is what is selected, or `None`. You don't have to look at
  it: the tool only moves what is selected.
- `values` holds the values by `key`, as for [modeling
  tools](tools.md#the-function).
- `context.mode` is `"point"`, `"edge"`, `"polygon"` or `"item"`: the
  selection mode. On a Mesh Stack operation it is always `"item"`, and
  nothing is selected.

Weights go from 0 to 1, or from -1 with `signed = true`. Another number, or
too few of them, is an error. If the function raises one, the message shows
in the status bar and the mesh keeps its last good result.

The same mesh and values must always give the same weights. For random ones,
work them out from a seed, as `random_falloff` does.

## What Operandi does for you

- **Speed.** Your function is called once for the whole mesh. A drag with
  the tool doesn't call it again, because the weights belong to the mesh as
  it was. When someone changes a value, Operandi doesn't wait: the last
  weights stay until the new ones are there.
- **Drop and Apply** do wait, and so do Mesh Stack operations and scripts.
- **Mixing** with other falloffs, **Invert** on a Mesh Stack row, symmetry,
  undo and redo.
- **Saving.** A scene keeps the values, also when someone opens and saves it
  without your kit. Until the kit is on, the falloff is left out and the
  Mesh Stack operation says so.

## What it can't do yet

- Keyframes on its values, or weights that change with time.
- Being drawn by a drag in the view when it is picked. It starts at its
  defaults.
- Shaping points outside the selection.

## Start it from somewhere else

| From | How |
|---|---|
| A button, menu entry or key of your kit | `Falloff falloff.kit.my_kit.steps` |
| A script or a command | `falloff.kit.my_kit.steps height:2 count:8 mix:add` adds it on top of the falloffs in use; `Falloff none` before it starts afresh. `tool.set falloff.kit.my_kit.steps off` takes it away. |
| A Mesh Stack operation | `meshop.falloffAdd type:falloff.kit.my_kit.steps`, then `meshop.falloffSet falloff:7 values:{{"height": 2}}` |
| An AI assistant | `tool_run` with `{"type": "falloff.kit.my_kit.steps", "height": 2}` in `falloffs` |

## Related

- [Falloffs in the Mesh Stack](../panels/mesh-stack-falloffs.md)
- [Modeling tools](tools.md)
- [Whole meshes](mesh-packet.md)
