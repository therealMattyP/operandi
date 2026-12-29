<!-- help-ids: ; template: tutorial ; since: 0.1.0 -->
# Tutorial 2: a panel with Python behind it

## What you'll make

A kit called **Line Up** that puts the selected items in a row with an
even gap. Its panel asks for the axis and the gap, and says what
happened. It takes about fifteen minutes.

The finished kit is
[`examples/kits/line_up`](https://github.com/operandi3d/operandi/tree/main/examples/kits/line_up).

Do [Tutorial 1](first-kit.md) first. A little Python helps, but you can
also copy, paste and look at what changes. Python comes with Operandi, so
there is nothing to install.

## Stage 1: say there is Python in the kit

1. In the **Kits** folder, make this:

```
line_up/
  kit.toml
  python/
    line_up/
      __init__.py
```

2. Put this in `kit.toml`:

```toml
[kit]
id = "line_up"
name = "Line Up"
version = "1.0.0"
api_version = 2
licence = "MIT"
authors = ["Operandi contributors"]
description = "Tutorial kit: puts the selected items in an evenly spaced row."

[python]

[[python.command]]
name = "arrange"
label = "Arrange"
description = "Puts the selected items in a row."
args = ["axis", "gap"]
```

`[python]` says the kit has a Python part. Operandi looks in the folder
`python` for a module named like the kit's id, which is why `line_up`
appears twice.

`[[python.command]]` makes the command `line_up.arrange`. It calls the
Python function of the same name, with the values listed in `args`.

## Stage 2: write the function

Put this in `python/line_up/__init__.py`:

```python
"""Line Up: puts the selected items in an evenly spaced row."""
import operandi

CHANNELS = ("pos.X", "pos.Y", "pos.Z")


def arrange(axis="0", gap="1.0"):
    # Every argument arrives as text, whether a panel or a person sent it.
    axis = int(axis)
    gap = float(gap)

    chosen = [item for item in operandi.items() if item["selected"]]
    if len(chosen) < 2:
        operandi.panel_set("row", "status", "Select two or more items")
        raise operandi.CommandError("Line Up: select two or more items")

    first = operandi.item_get(chosen[0]["id"])
    start = first["transform"]["translation"][axis]
    for place, item in enumerate(chosen):
        operandi.set_channel(item["id"], CHANNELS[axis], start + place * gap)

    operandi.panel_set("row", "status", f"Lined up {len(chosen)} items")
```

How it works:

- `import operandi` gives your code everything on the
  [Python reference](../scripting/python-reference.md).
- **Arguments are text.** `axis` arrives as `"0"`, not as the number 0,
  so the function converts it first. A choice arrives as its place in the
  list, counting from 0.
- `operandi.items()` lists every item, and `selected` tells you which ones
  are selected.
- `operandi.CommandError` stops the command and shows your message in the
  status line. Say what the person should do, not only what went wrong.
- The whole function is one undo step, however many items it moves.

## Stage 3: add the panel

1. Add this to the end of `kit.toml`:

```toml
[[menu]]
path = "Line Up/Open Panel"
command = "layout.window hash:kit.line_up.row"

[[panel]]
id = "row"
label = "Line Up"
status = "Select two or more items"

[[panel.field]]
key = "axis"
label = "Axis"
kind = "choice"
choices = ["X", "Y", "Z"]

[[panel.field]]
key = "gap"
label = "Gap"
kind = "distance"
default = 1.0

[[panel.button]]
label = "Arrange"
command = "line_up.arrange"
```

2. In the Kit Manager, click **Reload**, then turn the kit on.
3. Choose **Kits > Line Up > Open Panel**.
4. Add three mesh items and select them all.
5. Set **Gap** and click **Arrange**.

`status` in `[[panel]]` puts a line of text at the top of the panel, and
`operandi.panel_set("row", "status", ...)` changes it. The panel needs a
`status` line in `kit.toml` for that to work.

## Stage 4: break it on purpose

Finding out why something fails is most of the job, so practice once
while nothing is at stake.

1. Change `len(chosen) < 2` to `len(chosn) < 2`, save, and click
   **Reload**.
2. Click **Arrange**. The status line shows the last line of the error.
3. Open **System > Script Console**. It has the whole error, with the
   line number.
4. Put the `e` back and **Reload**.

`print("anything")` in your code shows up in the Script Console too.

## What you learned

- `[python]` and `[[python.command]]` connect a command to a function.
  The rules are on [The Python part of a kit](python.md).
- Panel values reach the function as text, and the function answers
  through the panel's status line.

Next: [your own mesh operation](mesh-operation-tutorial.md), or [work in
the background](background-tutorial.md).
