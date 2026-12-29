<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Making kits

A kit is an add-on for Operandi: a folder with a `kit.toml` manifest and
the files it needs, installed from a zip and turned on by the user. These
pages are for people who make kits. To install and use one, see
[Kits and extensions](../scripting/kits.md).

## Start here

New to kits? Make [your first kit](first-kit.md). It is one text file,
takes about ten minutes and needs no programming. After that, pick the
tutorial closest to what you want.

| Tutorial | You make | You need |
|---|---|---|
| [1. Your first kit](first-kit.md) | A command, a menu entry and a panel | A text editor |
| [2. A panel with Python behind it](python-panel.md) | A panel that arranges the selected items | A little Python |
| [3. Your own mesh operation](mesh-operation-tutorial.md) | Two Mesh Stack operations, one animated | Python |
| [4. A new file type](getting-started.md) | An importer for a simple file format | Python, a terminal |
| [5. Work in the background](background-tutorial.md) | A kit that watches the scene | Python |
| [6. Your own item, exported to a file](item-tutorial.md) | Items for a game, written to a file | Python |

[Recipes](recipes.md) has short answers to common wishes.

## What do you want to add?

| You want | Use | API | Page |
|---|---|---|---|
| A button that runs a few existing commands | `[[command]]` | 2 | [Kit commands](commands.md) |
| A command that works something out | `[python]`, `[[python.command]]` | 2 | [The Python part](python.md) |
| Entries in the **Kits** menu, a panel | `[[menu]]`, `[[panel]]` | 2 | [Menus and panels](ui.md) |
| Buttons in Operandi's own menus, toolbox and pies; keys | `[[form]]`, `[[keymap]]` | 2 | [Forms and keys](forms-and-keys.md) |
| Rows and buttons in an item's or a tool's Properties | `[[properties]]` | 2 | [Sections in Properties](forms-and-keys.md#sections-in-properties) |
| A page in the Preferences window | `[[setting]]` | 2 | [A Preferences page](ui.md#a-preferences-page) |
| A pane in the layout with a picture or a stack of layers | `[[view]]` | 2 | [Kit views](views.md) |
| An operation in the Mesh Stack | `[[meshop]]` | 2 | [Mesh operations](mesh-operations.md) |
| A selection rule for the steps in the Mesh Stack | `[[selection_op]]` | 4 | [Selection steps](selection-steps.md) |
| To read or change UVs, weights, colors or morphs | `operandi.mesh_read` | 2 | [Whole meshes](mesh-packet.md) |
| A link to another program | `[python]`, `[permissions]` | 2 | [Timers and threads](python.md#timers-and-threads) |
| A new file type to import | `[[importer]]` | 1 | [Importers](importers.md) |
| A way to export | `[python]` and a panel | 2 | [Reading the scene](scene-data.md) |
| A new kind of item | `[[item]]` | 3 | [Item kinds](items.md) |
| A new kind of material | `[[material]]` | 3 | [Kit materials](materials.md) |
| Another renderer | `[[renderer]]` | 3 | [Renderers](renderers.md) |
| A Hydra renderer plug-in | `[hydra]` | 3 | [kit.toml reference](manifest.md#hydra) |
| A modeling tool with drags, handles and Tool Properties | `[[tool]]` | 4 | [Modeling tools](tools.md) |
| A falloff, with handles, for tools and the Mesh Stack | `[[falloff]]` | 4 | [Falloffs](falloffs.md) |
| A channel driver, an item that draws itself, a tool that reacts to every click | a worker | 4 | [API 4 worker kits](api4-contract.md) |

**API** is the `api_version` your `kit.toml` needs. Write the lowest one
that has everything you use, so the kit runs on more versions of Operandi.
One kit can mix everything from API 1 to 3. An API 4 kit can hold all of
that too, except `[python]`: its Python runs in its worker. API 4 is still
changing.

## What a kit can't do yet

Knowing this before you start saves an afternoon:

- add a file type to **File > Export**;
- bring its own icons;
- dock a panel into the layout (a view can);
- draw its own dialogs. It can ask through Operandi's
  (`operandi.ask_values` and others in the
  [Python reference](../scripting/python-reference.md));
- add compiled plug-ins to Operandi itself. Compiled code goes in a helper
  program, or in the kit's own library for a
  [tool or Mesh Stack step](native-tools.md).

## Looking things up

- [kit.toml reference](manifest.md): every table and field.
- [Python reference](../scripting/python-reference.md): every function.
- [The render snapshot](ors.md): the file a renderer reads.
- [Troubleshooting](troubleshooting.md): error messages and fixes.
- [Packaging and shipping](packaging.md): making the file people install.
- [Porting a kit from the reference app](porting.md).

## Examples

| Folder | Shows |
|---|---|
| [`key_light`](https://github.com/operandi3d/operandi/tree/main/examples/kits/key_light) | Tutorial 1: a command, a menu entry and a panel, no code (API 2). |
| [`line_up`](https://github.com/operandi3d/operandi/tree/main/examples/kits/line_up) | Tutorial 2: a panel with Python behind it (API 2). |
| [`mesh_toys`](https://github.com/operandi3d/operandi/tree/main/examples/kits/mesh_toys) | Tutorial 3: two mesh operations (API 2). |
| [`save_reminder`](https://github.com/operandi3d/operandi/tree/main/examples/kits/save_reminder) | Tutorial 5: start, stop and a timer (API 2). |
| [`spawn_points`](https://github.com/operandi3d/operandi/tree/main/examples/kits/spawn_points) | Tutorial 6: an item kind and an exporter (API 3). |
| [`tri_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/tri_import) | Tutorial 4: a Python helper importer plus a command (API 2). |
| [`off_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/off_import) | An importer with a compiled Rust helper and a `build-kit.sh` (API 1). |
| [`command_macro`](https://github.com/operandi3d/operandi/tree/main/examples/kits/command_macro) | Commands only, no helper (API 2). |
| [`block_shop`](https://github.com/operandi3d/operandi/tree/main/examples/kits/block_shop) | A toolbox tab, a menu entry, a pie and a key, no code (API 2). |
| [`panel_press`](https://github.com/operandi3d/operandi/tree/main/examples/kits/panel_press) | A modeling tool that is also a Mesh Stack step (API 4). |
| [`native_demo`](https://github.com/operandi3d/operandi/tree/main/examples/kits/native_demo) | Two modeling tools written in C (API 4). |
| [`stud_placer`](https://github.com/operandi3d/operandi/tree/main/examples/kits/stud_placer) | A tool that reacts to clicks, drags and a key (API 4). |
| [`box_falloff`](https://github.com/operandi3d/operandi/tree/main/examples/kits/box_falloff) | A falloff with handles in the view (API 4). |
| [`random_falloff`](https://github.com/operandi3d/operandi/tree/main/examples/kits/random_falloff) | Yoshiaki Tazaki's RandomFalloff, brought over (API 4, MPL-2.0). |
| [`same_way`](https://github.com/operandi3d/operandi/tree/main/examples/kits/same_way) | A selection rule for the Mesh Stack, and a tool that selects with a click (API 4). |
| [`snapshot_preview`](https://github.com/operandi3d/operandi/tree/main/examples/kits/snapshot_preview) | A renderer: a Rust helper that reads the render snapshot and writes EXR (API 3). |
| [`fixtures/kits/reference_demo`](https://github.com/operandi3d/operandi/tree/main/fixtures/kits/reference_demo) | A hand-written reference-style kit for `operandi.kit.check`. |

## Licence for your kit

Your kit can use any licence you choose, open or closed, free or paid.
The kit SDK (the Kit API headers, the Python `operandi` module, these
pages and the example kits) is under the MIT licence, so you can copy
from it freely; keep the MIT notice with anything you copy. One example,
`random_falloff`, is somebody else's work under MPL-2.0; its folder has
that licence. Operandi
itself is GPL with a kit exception: a kit that uses only the documented
kit interface doesn't have to be GPL. The details are in
[LICENSE-SDK](https://github.com/operandi3d/operandi/blob/main/LICENSE-SDK)
and
[KIT-EXCEPTION](https://github.com/operandi3d/operandi/blob/main/KIT-EXCEPTION).

For a closed-source kit with no room for doubt, put its code in a helper
program or a kit worker, which run in their own process. A Python part
that runs inside Operandi is covered for Operandi's own code, but a few
parts of Operandi come from other GPL projects, and the kit exception
can't speak for those.

Contributors working on Operandi itself will find where kits live in the
code, and the rules kits are built on, in
[docs/KITS.md](https://github.com/operandi3d/operandi/blob/main/docs/KITS.md).

## Related

- [Kits and extensions](../scripting/kits.md)
- [Python scripting](../scripting/python.md)
