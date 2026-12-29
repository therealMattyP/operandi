<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# For developers

This page is the starting point if you want to write code for Operandi:
scripts, procedural meshes, add-ons, or another program that drives it.
It says which way in fits what you want to make, and where the full
lists of commands and functions are.

Everything in Operandi is a command with a name and a line of arguments,
such as `poly.flip` or `operandi.time.set frame:12`. Buttons, menus, keys
and scripts all run those same lines, so anything you can do by hand, your
code can do too, with the same checks and the same undo steps.

## Pick a way in

| You want to | Use | Start here |
|---|---|---|
| Automate something once, or try ideas | A Python script, in the **Script Console** or a `.py` file | [Python scripting](python.md) |
| Make a shape that rebuilds when its settings change | A **Python Mesh Op** in the Mesh Stack | [Python Mesh Op](python-mesh-op.md) |
| Add commands, menus, panels, importers, renderers or item kinds that other people install | A **kit** | [Making kits](../kits/README.md), then [Your first kit](../kits/first-kit.md) |
| Drive Operandi from another program or an AI agent | The test bridge (**Window > MCP Bridge**) | [Scripting and the test bridge](README.md) |

## The full lists

- **[Python reference](python-reference.md):** every function of the
  `operandi` module, every query a script can ask, and the script
  commands.
- **[Commands](../reference/commands.md):** every command Operandi
  has, grouped by area, with its arguments, what it does and an example
  line.
- **[kit.toml reference](../kits/manifest.md):** every table and field a
  kit's manifest can have.

The Python reference and the Commands page are made from Operandi's own
code, so they always match the version they came with.

## A first script

Open **System > Script Console**, or save this as a `.py` file and run it
with **System > Run Script…**. It prints every item in the scene:

```python
import operandi

for item in operandi.items():
    print(item["id"], item["kind"], item["name"])
```

From there:

- `operandi.run("<command line>")` runs any command from the
  [Commands](../reference/commands.md) page.
- `operandi.query("<query>")` asks a question and gives the answer back as
  Python lists and dictionaries.
- `operandi.mesh_get()` and `operandi.mesh_set()` read and write a mesh's
  points and polygons in one call. `mesh_get(evaluated=True)` reads the
  mesh as its Mesh Stack leaves it.
- `with operandi.undo_group("My script"):` makes everything inside one
  undo step.

## Find the command for something

Do it once by hand, then look in the **Command History** panel: each step
on its **History** tab shows the command line it ran. Copy that line into
your script. Typing `help <command>` in the command line shows one
command's help.

## Good to know

- Scripts name items by id (a number), not by name, because two items can
  share a name.
- Distances are in metres, percents are 0-1 and angles are in radians,
  unless you type a unit (`50cm`, `50%`, `30deg`).
- Operandi comes with its own Python, so you don't need to install one.
  Scripts get the standard library, not your own `site-packages`.
- What scripts can't do yet is listed under
  [Limits](python.md#limits).

## Related

- [Python scripting](python.md)
- [Python reference](python-reference.md)
- [Commands](../reference/commands.md)
- [Making kits](../kits/README.md)
