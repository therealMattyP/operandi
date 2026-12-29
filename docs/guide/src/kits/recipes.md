<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Kit recipes

Short answers to "how do I…". Each one drops into a kit you already have.
Replace `my_kit` with your kit's id.

## Put an existing command in the Kits menu

A menu entry can run any of Operandi's command lines. No command of your
own is needed.

```toml
[[menu]]
path = "My Kit/New Area Light"
command = "item.create light.area"
```

## Use a folder of Python scripts as menu entries

Put the scripts in one kit and give each a function. The kit's module
imports your files, and each function becomes a command.

```toml
[python]

[[python.command]]
name = "cleanNames"
label = "Clean Names"

[[menu]]
path = "My Kit/Clean Names"
command = "my_kit.cleanNames"
```

```python
# python/my_kit/__init__.py
from .clean_names import cleanNames
```

The `.` in front of `clean_names` means "the file next to this one".
**Reload** reads `__init__.py` again but not the files it imports, so
restart Operandi after you change one of those.

## Rename the selected items

```python
import operandi


def rename(prefix="Part"):
    chosen = [i["id"] for i in operandi.items() if i["selected"]]
    for number, item in enumerate(chosen, start=1):
        operandi.select_items([item])
        operandi.run("item.name", name=f"{prefix} {number:02}")
    operandi.select_items(chosen)
```

`item.name` renames the active item, so the loop selects each item in
turn and puts the selection back at the end.

## Change a selected mesh's points

```python
import operandi


def flatten():
    mesh = operandi.mesh_get()
    points = [(x, 0.0, z) for x, y, z in mesh["points"]]
    operandi.mesh_set(points)
```

`mesh_get()` without an item reads the active mesh. `mesh_set` with only
points keeps the polygons, UVs and materials as they were. To change those
too, use [`mesh_read` and `mesh_write`](mesh-packet.md).

## Undo several changes together in a script

A kit command is already one undo step. In a script of your own, wrap the
changes:

```python
with operandi.undo_group("Three Boxes"):
    for number in range(3):
        operandi.run("mesh.new", name=f"Box {number}")
```

## Apply a panel without a button

A button with `auto = true` isn't shown. It runs each time a value
changes, once the mouse is let go.

```toml
[[panel.button]]
label = "Apply"
command = "my_kit.apply"
auto = true
```

## Show only the fields that matter

```python
def mode_changed(mode="0"):
    if mode == "0":
        operandi.panel_hide("settings", ["radius"])
    else:
        operandi.panel_hide("settings", ["width", "height"])
```

Give the panel an `auto` button that runs it. Each call replaces the list
of hidden fields; an empty list shows them all.

## Fill a drop-down while the kit runs

```python
names = [i["name"] for i in operandi.items() if i["kind"] == "mesh"]
operandi.panel_choices("settings", "target", names or ["No meshes"])
```

## Remember something with an item

Tags are small notes on an item. They save with the scene and follow
undo.

```python
operandi.set_tag(item_id, "MYKT", "source-42")
same = operandi.items(tag="MYKT", value="source-42")
```

## Keep a setting between sessions

Panel values are kept by themselves ([Kit menus and panels](ui.md)), and
settings people choose go on [a Preferences page](ui.md#a-preferences-page).
For anything else, use `operandi.settings` in your kit's Python code:

```python
folder = operandi.settings.get("last_folder", "")
operandi.settings.set("last_folder", "/renders/shot_010")
```

Values are numbers, text, `True`, `False`, `None`, lists and dicts. They
are kept in a plain text file, so don't put a password there. Removing the
kit forgets them, unless the person ticks **Keep Its Settings**.

## Keep a value with the scene

What belongs to one scene goes in `operandi.scene_data`. It is saved in
the scene file and follows undo:

```python
seed = operandi.scene_data.get("seed", 1)
operandi.scene_data.set("seed", seed + 1)
```

It holds the same kinds of values as `operandi.settings`. It stays in the
scene when your kit is off or not installed, so a scene that comes back
still has it.

## Do something when the scene changes

Ask for the kind of change with `operandi.on`, usually in `start(kit)`:

```python
import operandi

def start(kit):
    operandi.on("selection_changed", show_count)
    operandi.on("item_changed", moved, what="transform")

def show_count(event):
    count = len(operandi.selection()["items"])
    operandi.panel_set("main", "status", f"{count} selected")

def moved(event):
    for item in event["items"]:
        print("moved:", item["id"])
```

The function can read and set your panel, but not edit the scene. To edit,
hand the edit over with `operandi.post`. Your own edits are changes too, so
pass over them or the kit answers itself for ever:

```python
def added(event):
    if event["cause"] != "kit:my_kit":
        operandi.post(tidy_up, "Tidy Up")
```

`operandi.on` in the [Python reference](../scripting/python-reference.md)
lists every kind of change.

## Talk to a program on the same computer

Declare the port, start the connection in `start(kit)`, close it in
`stop()`, and bring news back with `operandi.post`. [Tutorial
5](background-tutorial.md#stage-3-when-you-need-a-thread) shows the
pattern.

```toml
[permissions]
network = ["localhost:9100"]
programs = ["My Renderer"]
```
