<!-- help-ids: ; template: concept ; since: 0.1.1 -->
# Selection steps from a kit

A step in the **Mesh Stack** can work on part of a mesh. Its
[Selection](../panels/mesh-stack-selections.md) rows say which part, with
rules such as **Select Border**. A kit (API 4) can add rules of its own.

Someone adds one with **(Add Selection)**, in **New** and then the folder
with the kit's name. It has everything the other rules have: **Invert**,
**Blend Mode**, **Convert From**, sharing and groups.

## A small rule

`kit.toml`, after the `[kit]` and `[runtime]` tables:

```toml
[[selection_op]]
id = "large"
label = "Select Large Polygons"
callback = "large"
picks = "polygons"

[[selection_op.field]]
key = "corners"
label = "Corners"
kind = "count"
default = 5
```

The Python file:

```python
def large(mesh, values, context):
    return [n for n, corners in enumerate(mesh.polygons)
            if len(corners) >= values["corners"]]
```

[`same_way`](https://github.com/operandi3d/operandi/tree/main/examples/kits/same_way)
is a bigger example. It finds the edges that run the same way as the ones
picked below it. It also has a tool that does the same where you click. Run
its `package.py` to make a folder you can install.

## The `[[selection_op]]` table

| Field | Required | What it does |
|---|---|---|
| `id` | yes | Lower-case letters, digits and `_`. The rule's type is `<kit id>.<id>.selop`. Don't change it once people use the kit. |
| `label` | yes | Its name in the Add browser and the Mesh Stack. |
| `callback` | yes | The function in the kit's Python file. |
| `hint` | no | A line under its values in **Properties**. |
| `picks` | no | `"points"`, `"edges"` or `"polygons"`: what the function always picks. Operandi turns that into what the step needs. Without it, the function has to pick what `mesh.selected_element` says. |
| `blend` | no | The **Blend Mode** a new row starts with: `"add"` (default), `"override"`, `"subtract"` or `"multiply"`. |
| `space` | no | `true` when the rule measures places or sizes. The row then has **Space**, and with **World** the points of `mesh` are in the world. |
| `time` | no | `true` when the result depends on the scene time. |
| `[[selection_op.field]]` | no | Its values, one table each: `distance`, `angle`, `percent`, `number`, `count`, `choice`, `check` or `text`. See [field kinds](manifest.md#field-kinds). |

## The function

It is called as `function(mesh, values, context)`.

| Argument | Holds |
|---|---|
| `mesh` | The mesh as it comes to the step: an [`operandi.Mesh`](mesh-packet.md) with every map |
| `mesh.selected` | What the rows below this one pick. An empty list when there are none |
| `mesh.selected_element` | `"point"`, `"edge"` or `"polygon"` |
| `values` | The fields, by key. Angles are in radians, percentages are fractions |
| `context.time` | The scene time in seconds, or `None` without `time = true` |

Return what the rule picks, in one of two ways:

- The numbers of the points or polygons. An edge is a pair of point numbers,
  in either order.
- One `True` or `False` for every point or polygon. This doesn't work for
  edges.

An empty list picks nothing. Changes to `mesh` are ignored: a rule only
picks.

The same input must give the same answer. Operandi keeps the answer, and
only asks again when the mesh, the rows below, a value or (with
`time = true`) the time changes.

## When it can't answer

If the function raises an error or picks something the mesh doesn't have, the
step shows the reason and passes the mesh on as it was. With the kit off, a
scene opens, keeps the row and its values, and works again once the kit is
on. **Freeze** the stack for someone who doesn't have the kit.

## Select with a click

A row in the Mesh Stack picks by a rule. To let someone pick by hand, make a
[tool that reacts to clicks](click-tools.md) with a `"select"` entry in its
plan.

## Use it without a mouse

| From | How |
|---|---|
| A command | `selop.create type:my_kit.large.selop` adds the rule to the step that is picked |
| A script | `selop.edit` with `values` changes its values, by key |
| Its values | `command_help my_kit.large.selop` lists them |
