<!-- help-ids: ; template: concept ; since: 0.1.1 -->
# Tools that react to clicks

Most [modeling tools](tools.md) only need values: Operandi turns drags and
handles into new values, and the kit works out the mesh. Some tools need the
clicks themselves. A pen puts a point where you click. A placer puts an
object there.

For those, a `[[tool]]` names a function with `events` in place of
`evaluate`. Operandi calls it for every press, drag, release and key. Each
time, it answers with **everything the tool made since it started**. So the
function never takes anything back: undo, **Drop**, **Apply** and cancel are
Operandi's.

## A small tool

`kit.toml`, after the `[kit]` and `[runtime]` tables:

```toml
[[tool]]
id = "pin"
label = "Pin"
hint = "Click to put a locator there"
events = "pin"
keys = ["backspace"]
layers = ["snapping"]
```

The Python file:

```python
def pin(event, values, context):
    pins = context.state or []
    if event.kind == "press" and event.position:
        pins.append(event.position)
    elif event.kind == "drag" and pins and event.position:
        pins[-1] = event.position
    elif event.kind == "key" and pins:
        pins.pop()
    return {
        "state": pins,
        "plan": [
            {"kind": "item", "key": f"pin{n}", "type": "locator", "position": at}
            for n, at in enumerate(pins)
        ],
    }
```

[`stud_placer`](https://github.com/operandi3d/operandi/tree/main/examples/kits/stud_placer)
is a bigger example. It puts studs on the surface you click, and you can
drag them by the marks it draws. Run its `package.py` to make a folder you
can install.

## The `[[tool]]` table

`id`, `label`, `hint`, `modes`, `layers`, `time` and `[[tool.field]]` are as
for [other tools](tools.md#the-tool-table). These are new:

| Field | What it does |
|---|---|
| `events` | The function in the kit's Python file. It takes the place of `evaluate`. |
| `keys` | The keys it hears while the pointer is over a 3D view: any of `"enter"`, `"backspace"`, `"delete"`, `"up"`, `"down"`, `"left"` and `"right"`. Letters aren't possible, so a kit can't take a shortcut away. |
| `hover` | `true` also sends the pointer's moves with no button down. |
| `mesh` | `true` gives the function the active mesh as `context.mesh`, and lets it change that mesh. Without it, the tool works with no mesh selected. |

A tool with `events` can't have `evaluate`, `meshop`, `start`, a `haul` or a
`[[tool.handle]]`. The `"falloff"` layer needs `mesh = true`.

## What it hears

The function is called as `function(event, values, context)`.

| `event.kind` | When |
|---|---|
| `"start"` | The tool was picked, or **Apply** was pressed and it starts again on the result |
| `"values"` | Someone changed one of its values |
| `"press"` | The left button went down over a 3D view |
| `"drag"` | The pointer moved with the button down |
| `"release"` | The button came up |
| `"key"` | One of its `keys` was pressed. `event.key` says which |
| `"move"` | The pointer moved with no button down, with `hover = true` |

Points are in the world, in meters.

| Attribute | Holds |
|---|---|
| `position` | The point that was meant: the snapped one, else the surface under the pointer, else the Work Plane. `None` when there is none |
| `hit` | The surface under the pointer, or `None`: `item` (its id), `polygon` (its number in that item's mesh, or `None` on a subdivided or generated surface), `position` and `normal` |
| `plane` | Where the pointer meets the Work Plane, or `None` |
| `snapped` | Where snapping put it, with the `"snapping"` layer, or `None` |
| `ray` | Where the pointer points: `origin` and `direction` |
| `screen` | The pointer in the view, from its top left corner |
| `handle` | The number of the drawn mark the press took hold of, or `None` |
| `shift`, `control`, `alt`, `command` | Whether that key is held |

During a drag, `hit` is about the surface as it was at the press. What the
drag makes doesn't get in the way of the pointer.

With Alt held, and with the other mouse buttons, the view does what it does
with any tool.

`context` has `action_center`, `symmetry` and `time` as
[other tools](tools.md#the-function) do, and:

| Attribute | Holds |
|---|---|
| `state` | What the function answered as its `state` last, or `None` |
| `item` | The id of the active item, or `None` |
| `mesh` | The active mesh as the tool found it, with `mesh = true`. Every event gets a fresh copy |
| `to_item(point)`, `to_world(point)` | Take a point from the world to the mesh's own space, and back |

## What it answers

A dictionary with any of these, or `None`. What it leaves out stays as it
was.

| Key | Holds |
|---|---|
| `plan` | A list of everything the tool made since it started. See below |
| `draw` | A list of marks to draw in the 3D views |
| `state` | The function's own notes: numbers, texts, lists and dictionaries |
| `values` | New numbers for some of its fields, as a dictionary |

For a `"move"`, only `draw` can change.

**Keep what you need to know in `state`, not in a Python variable.** Undo
hands the function the older state again. A variable would still have the
newer one.

### The plan

Every entry has a `kind` and a `key`, a name of your choice. Entries are done
in order.

| `kind` | Does | Also takes |
|---|---|---|
| `"item"` | Adds an item | `type`, any type `item.create` makes, your kit's own included. `name`, `parent`, `position`, `rotation` and `scale` can be left out |
| `"mesh"` | Changes a mesh | `mesh`, an `operandi.Mesh`. `item` is the key of a new mesh item; without it, the active mesh, which needs `mesh = true` |
| `"channel"` | Sets a value of an item | `item` (an id, or the key of a new item), `channel` and `value` |
| `"select"` | Selects, in place of what was selected | One of `points`, `edges` (pairs of point numbers), `polygons` or `items` (ids, or keys of new items). See below |
| `"keep"` | Leaves the entry with this key as it was in the last plan | Nothing |

`"keep"` saves time. A tool with a big mesh doesn't have to send it again
when only something else changed.

A `"select"` entry also switches to the selection mode of what it selects.
Points, edges and polygons are those of the active mesh, after the entries
before this one, and need `mesh = true`. What is hidden or locked stays
unselected, as with a click. An empty list selects nothing. The example
[`same_way`](https://github.com/operandi3d/operandi/tree/main/examples/kits/same_way)
selects edges this way.

Positions are in meters and rotations in radians, in the parent's space.

A tool can change the channels of items it made. For other items the kit has
to ask for the capability `scene.channels.edit@1`.

If an answer can't be used, the message shows in the status bar and the
scene keeps the last good result.

### The marks

Each entry of `draw` has a `primitive`:

| `primitive` | Takes |
|---|---|
| `{"kind": "point"}` | `position` |
| `{"kind": "line"}` | `start`, `end` |
| `{"kind": "polyline"}` | `points`, and `closed` and `dashed` if you like |
| `{"kind": "ring"}` | `center`, `normal`, `radius` |
| `{"kind": "label"}` | `position`, `text` |

Beside it, `handle` gives the mark a number of its own. A press on it then
has that number as `event.handle`, for the whole drag. `role` picks the
color: `"guide"` (default), `"handle"` or `"active"`. `depth` is `"overlay"`
(default, always in front) or `"tested"` (hidden behind surfaces).

## Undo and the history

- One press, with its drag and release, is one undo step while the tool is
  on. So is a key, and so is a changed value.
- After **Drop**, the whole use of the tool is one undo step, as with any
  tool.
- The **Command History** gets a line for each press or key that changed
  something: `tool.event`, with the events in it. Running the line again
  while the tool is on does the same again.

Operandi never waits for your function while someone works. Presses,
releases and keys are never left out. Of the drags that pile up while your
function is busy, only the newest is sent.

## Use it without a mouse

| From | How |
|---|---|
| A command | `tool.set kit.pins.pin on`, then `tool.event kit.pins.pin {[{"kind": "press", "position": [0, 0, 0]}, {"kind": "release", "position": [0, 0, 0]}]}` |
| A script | `operandi.tool_run("kit.pins.pin", events=[...])` |
| An AI assistant | `tool_run` with the same list in `events` |
