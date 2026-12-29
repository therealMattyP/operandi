<!-- help-ids: ; template: tutorial ; since: 0.1.0 -->
# Tutorial 6: your own item, exported to a file

## What you'll make

A kit called **Spawn Points** for a game team: a new kind of item that
marks where players appear, and a panel that writes them all to a file
the game can read. It takes about fifteen minutes.

The finished kit is
[`examples/kits/spawn_points`](https://github.com/operandi3d/operandi/tree/main/examples/kits/spawn_points).

## Stage 1: the item

1. Make `spawn_points/kit.toml` in the **Kits** folder:

```toml
[kit]
id = "spawn_points"
name = "Spawn Points"
version = "1.0.0"
api_version = 3
licence = "MIT"
authors = ["Operandi contributors"]
description = "Tutorial kit: spawn point items, written to a JSON file for a game."

[python]

[[python.command]]
name = "export"
label = "Export"
description = "Writes every visible spawn point to a JSON file."
args = ["file"]

[[item]]
name = "spawn"
label = "Spawn Point"
size = [0.6, 1.8, 0.6]

[[item.field]]
key = "team"
label = "Team"
kind = "choice"
choices = ["Red", "Blue"]

[[item.field]]
key = "delay"
label = "Delay (Seconds)"
kind = "number"
default = 2.0

[[menu]]
path = "Spawn Points/Add Spawn Point"
command = "item.create spawn_points.spawn"

[[menu]]
path = "Spawn Points/Export Panel"
command = "layout.window hash:kit.spawn_points.export"
```

2. Make an empty file, `spawn_points/python/spawn_points/__init__.py`.
   The kit file promises Python, and stage 2 fills it in.
3. **Reload** in the Kit Manager and turn the kit on.
4. Choose **Kits > Spawn Points > Add Spawn Point**. A box the size of a
   person appears.
5. In **Properties**, open the **Kit Item** tab and set **Team** and
   **Delay (Seconds)**.

How it works:

- `[[item]]` needs `api_version = 3`.
- The item's type is the kit's id and its name: `spawn_points.spawn`.
- `size` is the box it draws as, in meters. The box is centered on the
  item, so raise it by 0.9 m to stand it on the ground.
- It is an ordinary item. It moves, parents, saves and undoes like the
  rest. A scene that has them opens without the kit too, and keeps their
  values.

## Stage 2: the export

1. Add this to the end of `kit.toml`:

```toml
[[panel]]
id = "export"
label = "Export Spawn Points"
status = "Choose a file"

[[panel.field]]
key = "file"
label = "File"
kind = "file"
extensions = ["json"]
save = true

[[panel.button]]
label = "Export"
command = "spawn_points.export"
```

2. Put this in `spawn_points/python/spawn_points/__init__.py`:

```python
"""Spawn Points: writes the kit's own items to a JSON file."""
import json

import operandi

TEAMS = ("Red", "Blue")  # in the order of the choices in kit.toml


def export(file=""):
    if not file:
        operandi.panel_set("export", "status", "Choose a file first")
        raise operandi.CommandError("Spawn Points: choose a file first")

    found = [item for item in operandi.scene_snapshot()["kit_items"]
             if item["kind"] == "spawn_points.spawn" and item["visible"]]
    rows = []
    for item in found:
        world = item["world"]  # four rows; the last one is the position
        rows.append({
            "name": item["name"],
            "team": TEAMS[item["values"]["team"]],
            "delay": item["values"]["delay"],
            "position": world[3][:3],
        })

    with open(file, "w", encoding="utf-8") as out:
        json.dump({"spawn_points": rows}, out, indent=2)
    operandi.panel_set("export", "status", f"Wrote {len(rows)} spawn points")
```

3. **Reload**, then choose **Kits > Spawn Points > Export Panel**.
4. Click **Browse…**, name a file, and click **Export**.

The file looks like this:

```json
{
  "spawn_points": [
    {
      "name": "Spawn Point",
      "team": "Blue",
      "delay": 2.0,
      "position": [3.0, 0.9, 0.0]
    }
  ]
}
```

How it works:

- `kind = "file"` makes a text box with a **Browse…** button, and
  `save = true` makes it ask where to save a new file.
- `operandi.scene_snapshot()` describes the whole scene. Its `kit_items`
  list has every item made by a kit.
- `world` is where the item really is, with its parents taken into
  account. It has four rows, and the last one starts with the position.
- A choice is saved as its place in the list, so the code turns `1` back
  into `Blue`.

A kit can't add itself to **File > Export** yet, so exporters have their
own panel or menu entry.

## What you learned

- [Item kinds](items.md) are declared in `kit.toml`, with their values.
- [Reading the scene](scene-data.md) describes everything else in the
  snapshot: meshes, lights, cameras, materials.
