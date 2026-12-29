<!-- help-ids: operandi.kit.check, operandi.kit.list, operandi.kit.install, operandi.kit.enable, operandi.kit.disable, operandi.kit.reload, operandi.kit.openFolder, operandi.kit.remove, operandi.kit.manager, Import Structure ; template: concept ; since: 0.1.0 -->
# Kits and extensions

A kit is an add-on that extends Operandi. It can add file types to **File
> Import**, commands, entries in a **Kits** menu, panels and views, mesh
operations, items, materials and renderers. This page shows how to
install, turn on and manage kits and how to use what they add. To make
one, see [Making kits](../kits/README.md).

Kits with a Python part use the interpreter included with Operandi on
macOS, Windows and Linux.

## Install a kit

Kits come as an `.opkit` package (some as a `.zip`), one per kind of
computer (Mac, Windows, Linux). To install one, do any of these:

- double-click the `.opkit` file in the Finder;
- drop it on Operandi's window;
- choose **System > Install Kit…** and pick it.

Operandi first shows what the kit is: its name, version, authors and
licence, what it adds (file types, commands, menu entries, panels) and
whether it replaces a version you already have. Nothing is installed yet.

- **Install and Turn On** (Return) installs the kit and turns it on at
  once. This is where you decide to trust it.
- **Install Only** installs it and leaves it off.
- **Cancel** (Escape) changes nothing.

A kit can run programs of its own on your computer. Only turn on kits
from people you trust. Operandi remembers which kits you turned on, and
those load by themselves when Operandi starts. A package Operandi can't
use (a broken `kit.toml`, or a kit for a newer Operandi) says why, and
nothing is installed.

## The Kit Manager

**System > Kits…** opens the Kit Manager, a window you can keep open
beside your work (it is listed under **Layout > Windows/Palettes** too).
It lists every kit in the **Kits** folder, each with:

- **On**: turns the kit on or off. Turning one on shows what it adds
  first, and asks.
- its version, licence, what it adds and any problem;
- **Show in Operandi's panels and menus**, for a kit that adds toolbox
  tabs, menu entries, pie entries or keys: turn it off to keep the kit and
  its commands without those;
- **Show Folder** and **Remove…** (asks first, then turns the kit off and
  deletes its folder).

At the top: **Install Kit…**, **Reload** (reads the folder again after
you changed a kit by hand) and **Show Kits Folder**.

A kit you copied into the **Kits** folder yourself shows as **New**, with
a **Turn On…** button. Operandi never turns such a kit on by itself; when
it starts with new kits there, the status line says so.

## What kits add to Operandi's own menus

A kit can add entries to Operandi's menus, a toolbox tab, entries in the
empty places of a pie, and keys. They come and go with the kit. A kit's
key never replaces one that is in use; the
[Input Map](../interface/input-map.md#keys-from-kits) lists them all. You
can change what a kit added in the
[Form Editor](../interface/form-editor.md), like any other form.

## Kit menus and panels

A kit that is on can add entries to a **Kits** menu (before **Help**) and
panels of its own, listed under **Layout > Windows/Palettes**. A panel
shows the kit's values and buttons; a button runs one of the kit's
commands with those values. The **Command Macro** example has **Kits >
Command Macro > Add Pair** and a **Mesh Pair** panel. Turn the kit off and
they go away.

A panel's buttons can carry the kit's own icons, and its buttons and
values can come in titled groups. A panel can also show a picture the
kit's outside program writes, such as a renderer's current frame.

A kit can also add a kind of view, such as a renderer's live picture:
pick it from any view area's content arrow. Its top row holds the kit's
tools. A tool drawn pressed is on; a picking tool stays pressed until you
click it again, and each click on the picture meanwhile picks there (an
object, a focus point). Drop-down lists choose a value, such as the
preview size or the pass shown.

## Commands for managing kits

Everything above is a command too, for scripts:

- `operandi.kit.install path:{<package>}` installs without asking, left
  off (`replace:true` installs over the same kit); with no path it shows
  the install dialog.
- `operandi.kit.enable id:<id>` and `operandi.kit.disable id:<id>` turn a
  kit on and off; `operandi.kit.remove id:<id>` removes it.
- `operandi.kit.list` lists the kits in the status line;
  `operandi.kit.manager` shows or hides the Kit Manager.
- `operandi.kit.reload` and `operandi.kit.openFolder` do what their
  buttons do.

Importing with a kit works like any other import, from **File > Import**
or by dropping the file on the window. A kit may ask a few options first
in an **Import** dialog; it opens with the values you last chose. Click
**OK** (Return) to import or **Cancel** (Esc) to leave things as they are.

While the kit reads the file, a progress window shows a bar, what the kit
is doing ("Meshing: 6 of 14 parts") and how long it has taken. Operandi
stays responsive. **Cancel** (or Esc) stops the kit at once; your scene
is left as it was. The imported items arrive together when the kit
finishes, as one step you can undo. A kit that reports no progress shows
a moving bar instead.

If the kit fails, the import stops with the kit's own error message and
your scene is left as it was. A kit that takes longer than its time limit
is stopped.

## Commands from kits

A kit can add commands, such as `command_macro.pair`. Each one runs a few
of Operandi's own command lines in turn. Once the kit is on, you use its
commands like built-in ones:

- type them on the command line, with arguments by name
  (`command_macro.pair first:Left second:Right`) or in order
  (`command_macro.pair Left Right`). Put a value with spaces in braces:
  `macroDemo.namedMesh {Road Sign}`;
- put them on a menu, pie menu or toolbox button, the same way as any
  other command line;
- run them from a script with `operandi.run("command_macro.pair")`, or
  through the MCP bridge when all of the command's lines can run without
  the window;
- type `help <name>` to see what a command does and which kit it came
  from, and `command.list <word>` to find commands; kit commands show
  their kit's name in brackets.

A kit command is one undo step: **Undo** takes back everything it did. If
one of its lines fails, the command stops, everything it did so far is
undone, and the status line shows that line's message.

When you turn a kit off, its commands go at once. A menu entry or button
that names one stays where it is but shows in red and does nothing, until
you turn the kit on again.

If two kits that are on add a command with the same name, the kit whose
folder comes first by name keeps it. The other kit loads without that
command, and `operandi.kit.list` says so.

To try it, install the example kit from the source,
`operandi.kit.install path:{<source folder>/examples/kits/command_macro}`,
and turn it on with `operandi.kit.enable id:command_macro`.

## Renderers from kits

A kit can add an outside renderer. Once the kit is on, pick it in the
Render item's **Settings** tab, in the **Renderer** choice at the top
(or with `operandi.render.renderer name:<kit>.<renderer>`). **Render**
(F9), **Render Range** and the bridge then render through it, and its
pictures land in the Render window and save as Cycles renders do. The
rows only Cycles uses grey out but keep their values; Render Outputs the
renderer can't make are skipped, and the status line names them. The
**Preview** draws with it too if the kit supports live drawing, and with
Cycles if not.

A scene saved with a kit's renderer opens on a computer without the kit:
the Renderer choice shows the renderer's name in red, the scene saves it
back unchanged, and Render tells you to turn the kit on or pick another
renderer. To try it, install the example kit from the source,
`operandi.kit.install path:{<source folder>/examples/kits/snapshot_preview}`
(run its `build-kit.sh` first), and turn it on with
`operandi.kit.enable id:snapshot_preview`.

## Kits written for the reference app

Some kits were written for the reference app that Operandi follows, not
for Operandi. You can find out what such a kit would do here before you
install it:

1. Type `operandi.kit.check path:{/Users/me/Downloads/bevel_tools}`, with the
   kit's folder or `.zip` between the braces. Nothing in the kit runs:
   Operandi only reads its files.
2. The report lists every part of the kit, each marked **works**,
   **partly**, **not yet** (with the step of Operandi's kit work that
   makes it work) or **never** (with why), and the file it came from. It
   ends with the command names the kit uses and which of them Operandi
   doesn't have, most used first, and any tools it starts that Operandi
   doesn't have.

You can install and turn on such a kit like any other. In this version it
adds nothing yet when it's on; `operandi.kit.list` shows it as
"reference-style kit" with how many of its parts work and how many don't
yet. Its licence shows as "not stated" unless the kit says. A kit made
only for another kind of computer is listed as "not for this platform"
and can't be turned on.

Parts that never work here: compiled plug-ins (`.lx`, `.dll`, `.dylib`,
`.so` files), which are built for the reference app, and Perl or Lua
scripts (Operandi runs Python only). Their authors can rewrite them as a
helper program or in Python.

## Import STEP files with the STEP kit

The STEP kit (`step_import`, from
https://github.com/operandi3d/operandi-kit-step) reads `.step` and `.stp`
files from CAD programs. Install and turn it on as above, then import a STEP file from
**File > Import**.

- The assembly comes in as it was built: a group for each assembly, named
  as in the CAD file, and a mesh for each part, with its pivot on the part.
- A part used several times (screws, brackets) comes in once as a mesh;
  every other copy is a **Mesh Instance** of it, so editing the first one
  changes them all.
- Colours from the file become materials.
- The status line reports how many parts and unique parts came in, and
  how long each step took. A large assembly can take minutes; the
  progress window shows how far it is, and **Cancel** stops it.

The **Import STEP files** dialog asks:

- **Content**: **Geometry** meshes every part. **Structure Only** brings
  in the assembly (groups, names, placements and repeated parts as Mesh
  Instances) without meshing: each part arrives as its bounding box, in
  seconds, so you can look through a large assembly before meshing it.
- **Tolerance** (0.05 mm) and **Angle** (11.5°) set how closely the mesh
  follows the curved surfaces. Smaller numbers give more polygons.
- **SubD** brings each part in as a subdivision surface (Catmull-Clark)
  whose smooth surface lies on the CAD surface, with the sharp edges as
  creases at 100 %. It takes longer than polygons.
- **Instances** (on): repeated parts come in once, the others as Mesh
  Instances. Off: every part gets its own mesh.
- **Repeat Tolerance** (0.05 mm): how much two parts may differ and still
  count as the same part.

Operandi remembers these values. Rarer settings (the pivot of each part,
the support edges of the SubD cage, UVs, how many processes mesh at once)
are in `settings.toml` in the kit's folder (`operandi.kit.openFolder`,
then the `step_import` folder); the dialog's values win over the same
settings there. Installing a newer version of the kit with `replace:true`
replaces its `settings.toml`, but not the dialog's values.

### Pick the parts to import

If your kit uses **Content** to control part picking, choose **Geometry**
and click **OK** to import the whole file immediately. Choose the structure
option to pick parts first. Kits that always offer part picking open
**Import Structure** after **OK** for either choice.

The panel shows one row per assembly and placed part, with the number of
placements (**×**) and faces.

- Uncheck a part to leave it out. An assembly's check box turns
  everything in it on or off; it shows a dash when only some of its parts
  are checked. Drag down the check boxes to set several at once.
- **All** and **None** check or uncheck every part; the funnel (**F**)
  searches the names. The top row shows the file, the options you chose
  and how many parts are checked.
- **Import** brings in the checked parts only, behind the progress
  window. Parts you left out aren't meshed, so the import is faster, and
  assemblies with nothing left in them stay out.
- **Cancel** imports nothing. Importing another file replaces what the
  panel shows.

Repeated parts are in italic: they arrive as Mesh Instances of one mesh.
Each copy is its own row, so you can keep some copies and leave out
others.

## Put a script on a menu or button

Every menu and toolbox tab is a form, and a form's buttons run command
lines. Add a button whose line runs your script, and it works like a
built-in command.

This line adds a button to the **System** menu that runs a script file:

```python
import operandi

operandi.run("operandi.form.add",
             line="operandi.python.run file:{/Users/me/Scripts/wave.py}",
             form="menu.system")
```

You can type the same thing as a command line:
`operandi.form.add {operandi.python.run file:{/Users/me/Scripts/wave.py}} form:menu.system`.

- Open **System > Form Editor** to give the button a label, an icon, or a
  different place. You can also make a form of your own there, for a
  toolbox tab full of your scripts.
- Your changes are saved as your own copy of the form in the **Forms**
  folder, inside **Layouts** in Operandi's data folder. The shipped form
  stays as it was.
- `operandi.form.revert menu.system` puts the menu back the way it
  shipped and drops your copy.
- A script can't have a key of its own yet: the **Input Map** binds
  Operandi's own actions, not command lines.

## Scenes made with kits

A scene can hold items of a kind that comes from a kit. When that kit
isn't installed or is off, Operandi keeps such items safe instead of
refusing the file:

- the scene opens, and the item shows in the **Items** list marked as
  needing its kit;
- the viewport draws it as a dashed box where it sits;
- it is saved back exactly as it came, and works again once the kit is on;
- a script can read its values with
  `item.channel name:<value> value:? item:<id>`, but not change them.

Mesh operations of an unknown kind are kept the same way.

## Make a kit

[Making kits](../kits/README.md) explains how to make a kit. Start with
[your first kit](../kits/first-kit.md): it takes about ten minutes and
needs no programming.

## For developers building Operandi

If you build Operandi from source, two entry points already take additions
from outside Operandi's own tables. Both are Rust, compiled into your own
build; nothing is loaded while Operandi runs.

| Entry point | Adds | Rules it checks |
|---|---|---|
| `Registry::register` (`crates/operandi-core/src/commands/command_runtime.rs`) | Commands under a namespace of your own, such as `mykit.cable.make` | Every name starts with the namespace; no namespace or name of Operandi's own; something to run it |
| `meshop_types::register` (`crates/operandi-core/src/meshops/meshop_types.rs`) | A mesh operation type, with its form and default values | A dotted id such as `mykit.cable.item`; every value has a form field; the defaults read back |

Read [CONTRIBUTING.md](https://github.com/operandi3d/operandi/blob/main/CONTRIBUTING.md)
before you start; it covers licences and how changes get in.

## What isn't there yet

- a list of kits to download from inside Operandi;
- kit panels docked into a layout (they open as their own windows; kit
  views do dock);
- file types added to **File > Export** (a kit can write files from its
  own panel);
- kit entries in Operandi's own menus, or keys that a kit sets;
- any part of a kit written for the reference app working (the check
  report lists what will).

## Related

- [Python scripting](python.md)
- [Python reference](python-reference.md)
