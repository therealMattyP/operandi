<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Kit views

A kit view (API 2) is a pane in the layout, like the 3D view or the UV
view. The person picks it from any view area's content arrow. It can dock,
tab and tear off, and it saves with the layout. It shows one of two
things:

- **a picture** your kit writes to a file, such as a renderer's current
  frame;
- **a stack** of rows your kit describes in a file, such as a compositor's
  layers with a timeline.

A kit never draws pixels in Operandi's window. It writes files, and
Operandi draws them again whenever they change. How a person uses these
views is on [Kit menus and panels](ui.md#picture-views).

## A picture view

```toml
[kit]
id = "my_render"
name = "My Render"
version = "1.0.0"
api_version = 2
licence = "MIT"

[python]

[[python.command]]
name = "live"
label = "Live"

[[python.command]]
name = "focus"
label = "Pick Focus"
args = ["x", "y", "with"]

[[python.command]]
name = "region"
label = "Render Region"
args = ["x0", "y0", "x1", "y1"]

[[python.command]]
name = "pass"
label = "Show Pass"
args = ["value"]

[permissions]
folders = ["{cache}/my_render"]

[[view]]
id = "frame"
label = "My Render"
image = "{cache}/my_render/frame.png"
info = "{cache}/my_render/status.json"
info_keys = [["Samples", "samples"], ["Time", "stats.time"]]
region = "my_render.region"

[[view.button]]
label = "Live"
command = "my_render.live"
on = "live"

[[view.button]]
label = "Pick Focus"
command = "my_render.focus"
pick = true

[[view.choice]]
label = "Pass"
command = "my_render.pass"
items = [["Beauty", "beauty"], ["Depth", "depth"]]
current = "pass"
```

`status.json` is a file your kit writes, next to the picture:

```json
{"live": true, "samples": 128, "pass": "beauty", "stats": {"time": "0:12"}}
```

### `[[view]]`

| Field | What it does |
|---|---|
| `id`, `label` | Its name inside the kit (letters and digits, starting lower case) and the name people see. Both are required. |
| `image` | The picture. It must be inside a folder listed in `[permissions]`. |
| `stack` | A stack file instead of a picture; see below. A view needs `image` or `stack`. |
| `info` | A JSON file with the values the view shows, in the same folders. |
| `info_keys` | Which of those values show in a line under the picture, as `[label, key]`. A dot reaches inside: `stats.time`. |
| `region` | One of the kit's Python commands. It turns on **Region** mode: dragging a rectangle runs the command with `x0 y0 x1 y1`, from 0 to 1 starting at the top left. **Clear Region** runs it without them. |
| `settings_below` | `true` moves the drop-downs, **Fit**, **100%**, **To Render Window** and **Region** under the picture. |
| `navigate` | `true` when the picture follows the 3D view. The 3D view's own navigation drags then work on the picture. |
| `shared`, `shared_on` | A faster way to hand over large frames; see below. |

If `info` has a key named `click` that holds one of the kit's command
lines, a click on the picture runs it.

### `[[view.button]]`

| Field | What it does |
|---|---|
| `label`, `command` | Required, as for a panel's button. |
| `icon` | An `.svg` or `.png` inside the kit's folder. The button shows only the icon, with the label as its tooltip. |
| `on` | A key of `info`. The button looks pressed while that value is true. |
| `pick` | `true` makes it a picking tool. Pressed, it stays down, and each click on the picture runs the command with `x` and `y` from 0 to 1. If the command lists `with` in its `args`, that says which keys were held: `shift`, `command` or `shift+command`. |

### `[[view.choice]]`

| Field | What it does |
|---|---|
| `label`, `command` | The tooltip, and the command that runs with `value:<the choice>`. Required. |
| `items` | Fixed entries, `[label, value]` each. |
| `file` | Or a JSON file your kit writes: `{"items": [{"label": "Beauty", "value": "beauty"}], "current": "beauty"}`. |
| `current` | With `items`, the key of `info` that holds the value in use. |
| `tabs` | `true` draws a row of buttons instead of a drop-down. |

### Writing the picture

- PNG, JPEG, EXR and TIFF all work.
- Write to another file name in the same folder first, then rename it over
  the real one. The view then never sees half a picture.
- A picture larger than the graphics card can hold is scaled down to fit.

### Large, fast frames

Reading a new picture file for every frame is slow at 4K and above. A
renderer can instead write each frame into one file that Operandi keeps
open, named by `shared`. `shared_on` names a key of `info` that says
whether that frame should show. While there is no shared frame, the view
shows `image`.

The file is little-endian. It starts with a 64-byte header, followed by
two slots. Each slot has a 32-byte header and room for one frame.

| Where | Bytes | Holds |
|---|---|---|
| File header, 0 | 4 | The letters `OPKF` |
| 4 | u32 | Version, 1 |
| 8 | u64 | Frame count |
| 16 | u32 | The slot with the newest frame, 0 or 1 |
| 24 | u64 | Room for pixels in each slot, in bytes |
| Slot header, 0, 4 | u32 each | Width and height |
| 8 | u32 | Flags: 1 when the bottom row comes first |
| 16 | u64 | This frame's count |

The pixels are 8-bit RGBA. For each frame, write the slot the file header
does **not** name: pixels first, then the slot's header. Then update the
file header. Never shorten the file. For a larger frame, write a new file
and rename it over the old one.

## A stack view

Give a `[[view]]` a `stack` file instead of an `image`:

```toml
[[view]]
id = "layers"
label = "My Layers"
stack = "{cache}/my_render/layers.json"
```

```json
{
  "command": "my_render.stack",
  "tabs": [{"id": "main", "label": "Main"}],
  "tab": "main",
  "columns": [
    {"key": "on", "label": "", "kind": "check", "width": 24},
    {"key": "name", "label": "Layer", "kind": "label", "width": 160},
    {"key": "opacity", "label": "Opacity", "kind": "number",
     "min": 0, "max": 100, "suffix": "%"}
  ],
  "rows": [
    {"id": "glow", "depth": 0, "selected": true,
     "cells": {"on": true, "name": "Glow", "opacity": 80}},
    {"id": "base", "depth": 0,
     "cells": {"on": true, "name": "Base", "opacity": 100}}
  ]
}
```

Operandi keeps nothing of its own here. Each thing the person does runs
the file's `command`, which must be one of the kit's Python commands. Your
code changes its data and writes the file again.

| The person | Your command gets |
|---|---|
| clicks a tab | `action:tab id:main` |
| clicks a row | `action:select id:glow` |
| opens or closes a row | `action:open id:glow value:true` (or `false`) |
| changes a cell | `action:set id:glow key:opacity value:50` |
| is still dragging a number | `action:preview id:glow key:opacity value:47`, about ten times a second: show it, but don't keep it |
| drags a row | `action:move id:glow to:base place:above` (or `below`) |
| trims or moves a bar | `action:range id:glow start:10 end:48` |
| moves a key | `action:key id:glow from:10 to:14` |
| clicks the diamond of a property row | `action:keyhere id:glow key:opacity` |
| clicks a stopwatch | `action:animate id:glow key:opacity value:true` |
| drops an entry of a pass row | `action:drop value:depth id:glow place:above` |
| drags a pick whip | `action:whip id:glow key:matte to:base` |
| presses U | `action:reveal` |

List every argument your command may get in its `args`: `action`, `id`,
`key`, `value`, `to`, `place`, `start`, `end`, `from`. `from` is a
reserved word in Python, so write the function as
`def stack(action="", **values):` and read `values.get("from")`.

`id` always comes along; it is empty when no row is meant.

**Columns** have `key`, `label`, `kind` (`check`, `label`, `choice` or
`number`) and `width`. A choice takes `choices`, and `whip = true` in the
file gives it a pick whip. A number takes `min`, `max`, `suffix` and
`decimals`.

**Rows** come top first. Besides `id`, `depth` and `cells`, a row can have
`open` (`true` or `false` when it has rows under it), `selected`, `dim`
(faded), `note` (a few words after the name) and `fixed` (it can't be
dragged). A row under another one follows it with a larger `depth`. A
choice cell can carry its own list: `{"value": "a", "choices": ["a", "b"]}`.

**A timeline.** Add `"time": {"start": 1, "end": 120}`, in frames. Rows
then draw their `bar` (`[first, last]`) and `keys` (a list of frames).

**Menus.** A tab, a row and the stack itself can have a `menu`: a list of
entries. An entry is a command (`label`, `action`, `value`, `checked`), a
submenu (`label`, `items`), a `separator`, or a setting (`field`, with
`key`, `label`, `kind`, `value` and the number settings above). `animated`
on a setting gives it a stopwatch. The menu stays open while a setting is
changed: a command, a click outside or **Esc** closes it. A row with a
`field` of its own is a property row: it shows that one setting with key
buttons in place of the columns, and `pinned` keeps it in sight while its
parent is closed.

**Other keys.** `empty` is the text shown when there are no rows.
`no_drop` lists dragged values the stack refuses, each with the reason to
show: `{"main": "A comp can't go into itself"}`.

## Pictures in a panel

A small picture can also sit in an ordinary panel. See [Pictures in a
panel](ui.md#pictures-in-a-panel).
