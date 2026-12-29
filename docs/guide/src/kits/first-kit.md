<!-- help-ids: ; template: tutorial ; since: 0.1.0 -->
# Tutorial 1: your first kit

## What you'll make

A kit called **Key Light**: one click adds an area light with a name and
an intensity you choose. It has a command, an entry in the **Kits** menu
and a small panel. There is no programming in it, only one text file, and
it takes about ten minutes.

The finished kit is
[`examples/kits/key_light`](https://github.com/operandi3d/operandi/tree/main/examples/kits/key_light).

You need Operandi and a plain text editor. A word processor won't do: it
saves formatting along with the text.

## Stage 1: make an empty kit

A kit is a folder with a file named `kit.toml` in it. The folder has the
same name as the kit's **id**.

1. In Operandi, choose **System > Kits…**, then **Show Kits Folder**.
2. In that folder, make a new folder named `key_light`.
3. In `key_light`, make a file named `kit.toml` with this text:

```toml
[kit]
id = "key_light"
name = "Key Light"
version = "1.0.0"
api_version = 2
licence = "MIT"
authors = ["Operandi contributors"]
description = "Tutorial kit: adds a named area light with one click."
```

4. Back in the Kit Manager, click **Reload**. **Key Light** shows in the
   list, marked **New**.
5. Click **Turn On…** and confirm.

The kit is on. It does nothing yet, which makes it the safest kit in the
world.

`api_version = 2` says which kit API the kit is written for. Commands,
menus and panels came with API 2. The other fields are what people read
before they install the kit.

## Stage 2: add a command

Everything you do in Operandi has a **command line**: a short text such
as `item.create light.area`. A kit command runs a list of them.

1. Add this to the end of `kit.toml`:

```toml
[[command]]
name = "key_light.add"
help = "Adds an area light with a name and an intensity."
example = "key_light.add name:Rim intensity:20"
run = [
    "item.create light.area",
    "item.name {name}",
    "item.channel intensity {intensity}",
]

[[command.arg]]
name = "name"
type = "text"
default = "Key Light"
label = "Name"

[[command.arg]]
name = "intensity"
type = "float"
default = "10"
label = "Intensity"
```

2. Save the file and click **Reload** in the Kit Manager.
3. Type `key_light.add` on the command line and press Return. A light
   named **Key Light** appears.
4. Type `key_light.add name:{Rim Light} intensity:20`. The braces hold a
   value with a space in it together.
5. Press Ctrl+Z once. The whole light goes, although three lines made it.

How it works:

- `run` lists the lines in order. The new light is selected as soon as it
  is made, so the next two lines act on it.
- Each `[[command.arg]]` is a value the command takes. `{name}` in a line
  is replaced by that value.
- One kit command is one undo step. If a line fails, everything before it
  is undone too.
- Keep `run` above the `[[command.arg]]` parts. In this file format, a
  line belongs to the last `[[heading]]` above it.

To find the command line for something, search the
[command reference](../reference/commands.md), or type `command.list`
and a word.

## Stage 3: add a menu entry and a panel

1. Add this to the end of `kit.toml`:

```toml
[[menu]]
path = "Key Light/Add Key Light"
command = "key_light.add"

[[menu]]
path = "Key Light/Open Panel"
command = "layout.window hash:kit.key_light.light"
separator_before = true

[[panel]]
id = "light"
label = "Key Light"

[[panel.field]]
key = "name"
label = "Name"
kind = "text"
default = "Key Light"

[[panel.field]]
key = "intensity"
label = "Intensity"
kind = "number"
default = 10.0

[[panel.button]]
label = "Add Light"
command = "key_light.add"
```

2. Save, and click **Reload**.
3. Choose **Kits > Key Light > Open Panel**.
4. Type a name, set **Intensity**, and click **Add Light**.

How it works:

- `path` places the entry: submenus first, then its label. Kits always
  get the **Kits** menu, never Operandi's own menus
  (a [form](forms-and-keys.md) adds to those).
- The field's `key` is what connects it to the command. The **Add Light**
  button runs `key_light.add` and fills in `name` and `intensity`,
  because the panel has fields with those keys.
- `kit.key_light.light` is the panel's full name: `kit.`, the kit's id,
  then the panel's id.

## When something doesn't work

The Kit Manager shows the reason next to the kit. The two you are most
likely to meet:

- **unknown field**: a spelling mistake, or a line below the wrong
  `[[heading]]`.
- **must be in a folder named …**: the folder and the `id` differ.

[Troubleshooting](troubleshooting.md) lists the rest.

## Stage 4: share it

Zip the `key_light` folder and rename the `.zip` to `.opkit`. Anyone can
double-click that file to install the kit. [Packaging and
shipping](packaging.md) has the details.

## What you learned

- A kit is a folder with a `kit.toml`; **Reload** reads your changes.
- [Kit commands](commands.md) run Operandi's own command lines.
- [Menus and panels](ui.md) are described in the same file, and a
  panel's keys fill in a command's values.

Next: [a panel with Python behind it](python-panel.md), for things a list
of commands can't work out.
