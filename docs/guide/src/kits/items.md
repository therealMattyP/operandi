<!-- help-ids: item.create, operandi.kit.itemDraw ; template: concept ; since: 0.1.0 -->
# Item kinds

A kit (API 3) can add its own kinds of item: a renderer's light, a
proxy that stands for a big file, a settings object. Once the kit is on:

- `item.create <kit id>.<name>` adds one at the top level, alone
  selected (`parent:<item id>` puts it under an item). A kit usually
  offers it as a Kits menu entry (`[[menu]]` with that command).
- It is an ordinary item: it has a transform, a parent, tags and user
  channels, and moves, saves and undoes like any other. It holds no
  mesh and draws in the 3D view as its box.
- Properties shows a **Kit Item** tab with one row per value the kit
  declares, in its order. Each change is one undo step (a drag is one
  step), and so is `item.channel <key> <value> item:<id>`, which scripts
  and kit commands use. `item.channel <key> ? item:<id>` reads a value.
  The rows work while a tool is on.
- `operandi.scene.snapshot` lists every kit item under `kit_items`, so
  the kit's renderer or bridge can use it (below).

A scene with kit items opens without the kit, too. The items keep their
values, show **Needs kit** in the Items list, can't be edited, and save
back exactly as they came.

## The `[[item]]` table

```toml
[kit]
id = "studio"
name = "Studio Lights"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"

[[item]]
name = "softbox"
label = "Softbox"
size = [1.0, 0.6, 0.2]

  [[item.field]]
  key = "power"
  label = "Power"
  kind = "number"
  default = 10.0

  [[item.field]]
  key = "shape"
  label = "Shape"
  kind = "choice"
  choices = ["Rectangle", "Disc"]

[[menu]]
path = "Studio/Add Softbox"
command = "item.create studio.softbox"
```

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Letters and digits, starting lower case; the item type is `<kit id>.<name>`. |
| `label` | text | yes | The new item's name and the Kit Item tab's heading. |
| `version` | integer | no | The kind's data version (default 1), saved on each item so a later kit version can upgrade old items. |
| `size` | three numbers | no | The box it draws as, centred on its origin, in metres (default 1 m cube). |
| `[[item.field]]` | tables | no | Its values, with the same keys and kinds as [`[[meshop.field]]`](manifest.md): `distance`, `angle`, `percent`, `number`, `count`, `choice`, `check`, `text`, `item`, `items`. |

Typed values follow the field's kind: numbers, whole numbers, a choice
by its name or number, `true`/`false` (or `on`/`off`, `1`/`0`), an item
id, or ids as `1,2,3`. A value that doesn't fit is refused and changes
nothing. Angles are stored in radians and percents as fractions, as in
mesh operations.

## In the snapshot

`operandi.scene.snapshot` answers with a `kit_items` list:

```json
"kit_items": [
  {"id": 7, "name": "Softbox", "kit": "studio", "kind": "studio.softbox",
   "version": 1, "values": {"power": 10.0, "shape": 0},
   "world": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]], "visible": true}
]
```

`values` has every value the kind declares: one the item doesn't have
yet (the kit added a field after the scene was saved) comes with its
default. `world` is the item's world matrix by rows, as for
meshes: the last row starts with its position.

## Items that draw themselves (API 4)

An API 4 kit with a Python worker can give an item kind its own
drawing in the 3D view instead of the box: a ring, a cage, a dashed
outline, its name. Name a worker function with `draw`, and require the
`item.draw@1` capability:

```toml
[kit]
id = "sample_item_draw"
name = "Sample Item Drawing"
version = "0.1.0"
api_version = 4
licence = "GPL-3.0-or-later"
required_capabilities = ["item.draw@1"]

[runtime]
python = "marker.py"

[[item]]
name = "marker"
label = "Ring Marker"
size = [1, 1, 1]
draw = "draw_marker"

  [[item.field]]
  key = "radius"
  label = "Radius"
  kind = "distance"
  default = 0.5
```

| Field | Type | Required | Notes |
|---|---|---|---|
| `draw` | text | no | The worker function that returns the item's drawing. Needs an API 4 kit with a Python `[runtime]`; an API 3 kit with `draw` is refused when it loads. |
| `draw_time` | `true`/`false` | no | `true` when the drawing changes with the scene time, so Operandi asks again while you scrub. Default `false`. Needs `draw`. |
| `draw_inputs` | list of words | no | Other items the drawing is made from: `"children"` (every item below it, however deep) and `"links"` (the items its `item` and `items` values name). See [Drawings made from other items](#drawings-made-from-other-items). Needs `draw`. |

The function takes one argument, a dictionary, and returns a list of
draw entries:

```python
def draw_marker(arguments):
    radius = arguments["values"]["radius"]
    return [
        {"space": "item_metres", "depth": "tested", "role": "guide",
         "primitive": {"kind": "ring", "center": [0, 0, 0],
                       "normal": [0, 1, 0], "radius": radius}},
        {"space": "item_metres", "depth": "overlay", "role": "text",
         "primitive": {"kind": "label", "position": [radius, 0, 0],
                       "text": arguments["name"]}},
    ]
```

`arguments` holds `item` (its id), `name`, `kind`, `version`, `values`
(every field, with defaults filled in), `size`, `selected`, `active`
the kit's `generation` and `shaders` (the surface shader ids Operandi
holds for the kit, see below); with `draw_time`, also `time_ticks` and
`time_seconds`; with `draw_inputs`, also `inputs`, `inputs_cut` and
`ancestors` (the items above it, nearest first: `id`, `name`, `kind`
and, for a kit item, `kit_kind`). The sample in `fixtures/kit-api/item-draw` draws a ring
with spokes, a dashed square, the item's name and a shaded pyramid.

**What an entry can be.** `primitive.kind` is `line` (`start`, `end`),
`ring` (`center`, `normal`, `radius`), `point` (`position`), `label`
(`position`, `text`) or `polyline` (`points`, and optionally
`closed` and `dashed`). A polyline is one entry however many points it
has, so a curve or a dashed outline doesn't need hundreds of lines;
tools and widgets can use it too.

`mesh` (`points`, `triangles`, and optionally `colors`) is a shaded
preview surface, for item drawings only. `triangles` lists corner
numbers into `points`, three at a time, counter-clockwise seen from the
front; `colors` gives every point an sRGB colour from 0 to 1, or is left
out for the role's colour. It draws shaded and hidden behind geometry
like a mesh in every shading style but **Wireframe**, selected or not,
and a selected item's preview lights up like a selected
mesh. It isn't a mesh, though: you can't edit it, and renders and
exports don't see it. A kit that wants it rendered makes a real mesh or
uses a Mesh Stack step. A mesh entry must be `tested`, and every corner
number must name a point.

```python
{"space": "item_metres", "depth": "tested", "role": "guide",
 "primitive": {"kind": "mesh",
               "points": [[0, 0, 0], [1, 0, 0], [0, 0, 1]],
               "triangles": [[0, 2, 1]],
               "colors": [[0.2, 0.4, 0.9]] * 3}}
```

### Ray marched surfaces

`sdf` is a surface the graphics card traces pixel by pixel from WGSL
distance functions the kit writes, for item drawings only. It needs no
mesh, so a modelling kit (signed distance fields, implicit surfaces)
can show its result live while the user drags a value. It draws shaded,
hidden behind geometry and covering it like a mesh, and takes the
selection fill when the item is selected.

```python
SPHERE = """
fn kit_map(p: vec3<f32>) -> vec4<f32> {
  return vec4<f32>(length(p) - kit_params[0].x, kit_params[0].yzw);
}
fn kit_dist(p: vec3<f32>) -> f32 { return kit_map(p).x; }
"""

def draw_ball(arguments):
    r = arguments["values"]["radius"]
    surface = {"kind": "sdf", "shader_id": "ball",
               "params": [r, 0.9, 0.3, 0.1],
               "bounds": [[-r, -r, -r], [r, r, r]]}
    if "ball" not in arguments["shaders"]:
        surface["shader"] = SPHERE
    return [{"space": "item_metres", "depth": "tested", "role": "guide",
             "primitive": surface}]
```

- `shader`: WGSL defining `kit_map(p)`, the distance to the surface
  followed by its linear RGB colour, and `kit_dist(p)`, the distance
  alone, both in the item's own space. They read the kit's numbers as
  `kit_params`, an array of `vec4<f32>`. Names starting with `op_` are
  Operandi's. At most 1 MiB.
- `shader_id`: a name for the text, up to 64 bytes. Once Operandi holds
  a text under that id it is listed in `arguments["shaders"]`, and the
  kit may leave `shader` out: a drag step then sends only numbers, and
  nothing is compiled again. Put the structure of what you draw in the
  shader and every number in `params`.
- `params`: the numbers, a multiple of 4 (whole `vec4`s), at most 4 Mi.
  Python sends them as the reply's bulk data, not as JSON, so a list or
  an `array("f")` of a million numbers costs no more than its bytes.
- `bounds`: `[[x0, y0, z0], [x1, y1, z1]]`, the box in the item's space
  that is traced. Nothing outside it draws; a click inside it in Items
  mode selects the item.
- It must be `item_metres` and `tested`.

A shader is compiled with naga when its drawing arrives. One that
doesn't compile leaves the item its box, and the status line gives
naga's message. Numbers and shader texts count towards the kit's
192 MiB, not the item's 1 MiB. While the view moves, or for a moment
after a surface changed, it can trace at half resolution and sharpen
when it rests: **Kit Surfaces at Half Resolution While Moving** in
Preferences > Display (on by default).

**After a graphics driver reset.** A runaway shader can take the
graphics driver down. Operandi then keeps your work and starts again
(the next launch offers **Recover Scene**, see
[Getting started](../getting-started.md)), and the kits
whose surfaces were showing stay off in the new copy: their items show
their boxes, and the status line says so once. When you trust the kit
again, turn its surfaces on with `operandi.kit.surfaces id:<kit id>
on:true`; `on:false` turns them off by hand.

### Fields of an entry

- `space`: `item_metres` puts points in the item's own space, so the
  drawing moves, turns and scales with the item and its parents without
  asking the kit again. `world_metres` fixes them in the world. Screen
  points (`logical_points`) aren't allowed here.
- `depth`: `tested` hides lines, rings, points and polylines behind
  geometry; labels are always `overlay`.
- `role`: `guide`, `handle`, `active` or `text`, coloured by the theme.
  A selected item draws its guide lines in the selection colour.
- `color` (optional): the entry's own sRGB colour, three numbers from 0
  to 1, such as `[1.0, 0.5, 0.0]` for orange. It replaces the role's
  colour, and for a preview mesh it colours the points without a colour
  of their own. A selected item still draws in the selection colour.
  Only item drawings take a colour; a tool's or widget's list with one
  is refused.
- Handles that can be dragged aren't allowed in item drawings; editing
  stays with the kit's tool.

**When Operandi asks.** Once when the item first shows, then only when
its values, kind version or the kit's generation change (and the time,
with `draw_time`, and its inputs, with `draw_inputs`). Moving or selecting the item, orbiting the view or
undoing back to an earlier value never calls the kit again: the last
two answers are kept. Hidden items aren't asked until they show. The
call runs in the worker, never while the view paints; until the first
answer arrives, the item shows its box. After that it keeps the last
drawing that came until a newer one is there, so a fast drag is followed
a few frames behind.

**When something is wrong**, the item draws its dashed box, as it does
without the kit, and the status line says why once:
`Kit sample_item_draw: Ring Marker (item 7) draws its box: …`. That
happens when the list has a number that isn't finite, a label over 256
bytes, a screen point, a handle, a mesh corner number with no point
or a colour outside 0 to 1, when one item's list is over 1 MiB, or
when all of a kit's drawings together are over 192 MiB. A kit that
is off, failed or doesn't answer also leaves its items as boxes.

Clicking a drawn line, ring, point, polyline or preview mesh in Items
mode selects the item. Drawings belong to the 3D view only: they aren't saved, and
renders, exports and the snapshot don't see them.

`operandi.kit.itemDraw item:<id>` asks the kit once, without the 3D
view, and answers with the checked list as JSON
(`{"item", "kind", "valid", "bytes", "surface_bytes", "draw"}`), or
`valid: false` and the reason. Scripts and tests use it to see what an
item would draw. It holds no shader texts, so a surface that leaves its
text out is refused there.

### Drawings made from other items

A drawing can be made from other items: a modelling kit's object made
of its child shapes, a curve item that follows a linked mesh. List them
with `draw_inputs`, and `arguments["inputs"]` describes each one:
`id`, `name`, `kind` (`mesh`, `kit`, `locator` …), `parent`,
`visible`, `matrix` (its placement relative to the drawn item: four
rows, the axes and then the position), and for a kit item `kit_kind`
and `values`, for a mesh `mesh_revision` (it changes whenever the
mesh's points or polygons do). At most 4,096 are listed;
`inputs_cut` is `true` when there were more.

Operandi asks again when any of that changes, or the items above it
do (a new parent), undo and redo included.
Moving the drawn item together with its children doesn't change their
relative placement, so it doesn't ask.

**Asking again by hand.** For a change Operandi can't see, such as a
distance grid the kit finished working out in the background, the kit
runs `operandi.kit.itemRedraw item:<id>` (from Python,
`operandi.run("operandi.kit.itemRedraw item:12")`). It isn't an undo
step and changes nothing in the scene.
