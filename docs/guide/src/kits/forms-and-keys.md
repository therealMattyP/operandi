<!-- help-ids: operandi.kit.showInInterface, operandi.kit.keyOn ; template: concept ; since: 0.1.0 -->
# Kit forms and keys

A kit can put its buttons where people already look: in Operandi's own
menus, as a toolbox tab, at the end of the mode bar, in a pie menu, and in
item, tool and Material Properties. It can bring keys for its commands and
pictures for its buttons too. All of it is data in the kit folder, with no
code (`api_version = 2` or later).

When the kit is turned off, everything it added goes away.

`examples/kits/block_shop` has all of it: a **Blocks** toolbox tab, an
entry in the **Item** menu, a button on the mode bar, a **Blocks** tab in
every mesh's Properties, a pie and a key.

An Operandi that doesn't have these tables yet (before December 2026) and
refuses the kit with `unknown field`.

## Forms

Every menu, tool bar, toolbox tab and pie is a **form**: a `.json` file
that lists buttons. List your kit's form files in `kit.toml`:

```toml
[[form]]
file = "forms/tab.json"     # inside the kit folder
tab = "Blocks"              # optional: makes it a toolbox tab of this name
tool_set = "Model"          # optional: which tool set the tab is in (Model)

[[form]]
file = "forms/item_menu.json"
```

The easiest way to make the file is in the
[Form Editor](../interface/form-editor.md): make a form, fill it, then
export it with `operandi.form.export`. Then change the `id` in the file.
This one adds an entry to the end of the **Item** menu:

```json
{
  "version": 1,
  "id": "kit.block_shop.itemMenu",
  "label": "Block Shop",
  "style": "menu",
  "slot": { "form": "menu.item", "at": "tail" },
  "controls": [
    { "divider": "" },
    { "command": "block_shop.blockout", "label": "New Blockout" }
  ]
}
```

- **`id`** starts with `kit.`, your kit's id and a dot.
- **`slot`** says where it goes: the `id` of the form it joins (the Form
  Editor shows each one in grey), and `head` or `tail` for its start or
  its end. `sort` orders two forms in the same place, lower first. You can
  join any form Operandi comes with, or another of your own, but not
  another kit's.
- A form has a tab or a slot, not both. With neither it doesn't show by
  itself: open it from another form, or as a pie.
- **`command`** can be one of your commands or any Operandi command.
- **`icon`** is the name of one of Operandi's own icons. **`iconFile`** is
  [a picture of your own](#your-own-pictures).
- `keyEquivalent` is refused too: use a [key](#keys).

### In a pie

Entries for a pie Operandi comes with fill its **empty** places, in order.
What is already in a pie never moves, because people learn a pie by
direction. Many pies are full; the Kit Manager then says there is no room.
A pie of your own is usually better: give the form `"style": "pie"` and
open it with `operandi.pie.open kit.block_shop.pie`.

### On the mode bar

Join the form `bar.mode` to put buttons at the end of the
[mode bar](../interface/window.md), after Operandi's own:

```json
{
  "version": 1,
  "id": "kit.block_shop.modeBar",
  "label": "Block Shop",
  "style": "horizontal",
  "slot": { "form": "bar.mode", "at": "tail" },
  "controls": [
    {
      "command": "block_shop.blockout",
      "label": "New Blockout",
      "iconFile": "icons/block.svg",
      "noLabel": true
    }
  ]
}
```

With `noLabel` a button with a picture shows only the picture, and its name
is in the tooltip. Room is short up there, so bring one or two buttons. Kit
buttons are the first to move into the **»** menu: they show on the bar
itself only in a window about 2000 points wide, and in that menu otherwise.

Kits can't add to the menu bar's row, a view's header or the timeline.

### What people can change

Your forms show in the Form Editor under your kit's name. Changing one
makes a copy, as with Operandi's own forms, and **Revert to the Kit's**
drops it again. A copy stays when the kit is off. Its buttons then show in
red until the kit is back.

## Your own pictures

A button can wear a picture from your kit's folder: `iconFile` in a form,
`icon` on a [Properties button](#sections-in-properties). It shows in the
toolbox, on the mode bar, in pies and in Properties. Lists that open from a
button, and menus, show names only.

- The picture is square: a `.svg`, `.png` or `.jpg` inside the kit folder.
  Its path is written from there, as in `icons/block.svg`.
- 64 by 64 pixels is plenty. Over 1024 pixels or 1 MB is refused.
- For people who use light colours you can add a second picture with
  `.light` in its name: `block.light.svg` beside `block.svg`. Without one
  the first shows everywhere.

A picture that can't be used is a **Problem** in the Kit Manager, and its
button shows without it.

## Sections in Properties

`[[properties]]` adds a section to the Properties of a kind of item, a tool
or a [Material layer](#a-button-on-a-material-layer). For example, on a mesh:

```toml
[[properties]]
target = "item:mesh"
tab = "Blocks"
label = "Block"

[[properties.field]]
channel = "rotOrder"
label = "Rotation Order"
kind = "choice"
choices = ["XYZ", "XZY", "YXZ", "YZX", "ZXY", "ZYX"]

[[properties.button]]
label = "New Blockout"
command = "block_shop.blockout"
icon = "icons/block.svg"
```

- **`target`** is `item:` and a kind of item, or `tool:` and the command
  that starts a tool (`tool:Bevel`). The kinds are the words
  `operandi.item.list` answers: `mesh`, `light`, `camera`, `locator` and so
  on. A kit's own kind works too (`item:splat.cloud`), and `item:any` is
  every item. Use `material` for a single Material layer.
- **`tab`** is a tab the item has, such as `Mesh`, or a new one. Without it
  the tab has your kit's name. A tool's Properties have no tabs.
- **`when`** is a command line; the section shows only while it can run.
- Your section always comes after Operandi's own rows.

### Rows

A row shows one value, and changing it there is the same as running the
command:

- **`channel`**: a channel of the selected item, by the name `item.channel`
  takes (use its own words as the `choices`), or the name of a
  [user channel](../panels/properties.md). It needs a `label` and a
  `kind`. Each change is one undo step and is saved with the scene. For an
  item without that channel the row is grey, so give people a button that
  adds it. With several items selected, the row is the last one's.
- **`setting`**: one of your [settings](ui.md#a-preferences-page), by its
  `key`. It is the same value as in the Preferences window. Tool sections
  can have only these and buttons.

### Buttons

`command` is one of your commands or any Operandi command. `{items}` in it
becomes the ids of the selected items, with commas between them:
`command = "block_shop.stack items:{items}"`.

### A button on a Material layer

To open a kit editor for the Material someone is looking at, put a button
on **Material Ref**. Try this small kit first. Its `kit.toml` reads:

```toml
[kit]
id = "finish"
name = "Finish"
version = "1.0.0"
api_version = 2
licence = "MIT"

[python]
[[python.command]]
name = "inspect"
label = "Inspect"
args = ["layer", "group", "tag"]

[[properties]]
target = "material"
label = "Finish"
# renderer = "moonray.moonray"

[[properties.button]]
label = "Inspect"
command = "finish.inspect"
material_context = true
```

Put this in `python/finish.py`:

```python
def inspect(layer=None, group=None, tag=None):
    print("Layer", layer, "group", group, "tag", tag)
```

Turn the kit on, select one Material in the Shader Tree and click
**Inspect** under **Finish**. Look in the Script Console. For a Material
named *Blue finish* in a group tagged *Bottle glass*, the command might be
`finish.inspect layer:7 group:6 tag:"Bottle glass"`.

- `material_context = true` adds those named arguments to the command at
  the time of the click. Leave their names free in `command`. The values
  arrive as text. Use the layer id to tell layers with the same name apart.
- `group` is the nearest Material Group, looking through folders. A Material
  directly under Render gets only `layer`. Only a named, non-inverted
  Material tag on that group supplies `tag`. Blank tags and tags with
  control characters are left out. Never substitute a row name.
- Uncomment `renderer` to show the section only while that renderer is
  active. Use the full renderer id. The section stays hidden for multiple layers.
- For an editor that stays open, keep the target from the click. Check the
  document and layer again before applying an edit. The button adds no
  storage to the scene.

### Edit a renderer setting on a Material layer

You can put fields directly on **Material Ref**. The renderer stores
these values in the scene under the exact Material tag name. Groups
with the same tag share the values.

If you rename a tag, its old values stay under the old name. Rename it
back to use them again. Copying or importing a material into another
scene leaves its renderer settings behind. The copy uses the destination
scene's values for that tag, or the defaults if the tag has none.

In your renderer's API 3 or later [list response](renderers.md#renderer-settings),
add a string setting to `settings`. Use an empty JSON object as its default.

```json
{"key":"finishes","label":"Finishes","type":"string","default":"{}"}
```

In `kit.toml`, add a section for your renderer. Replace `toy.fast`
with its full id.

```toml
[[properties]]
target = "material"
renderer = "toy.fast"
label = "Finish"
material_map = "finishes"

[[properties.field]]
material = "polished"
label = "Polished"
kind = "check"
hint = "Polish the surface of this material."

[[properties.field]]
material = "radius"
label = "Radius"
kind = "distance"
min = 0.0
max = 1.0
enabled_by = "polished"
hint = "Set the polishing radius."
```

Choose your renderer on the **Render** item. Select a single Material
layer in a group tagged *Blue glass*. On **Material Ref**, turn on
**Polished** and set **Radius** to 2 mm. If the group has no exact
Material tag, the controls are grey. Hover over a row to see why.
In your helper, parse the string at `render.renderer_settings.finishes`
in the snapshot. For this example it holds
`{"Blue glass":{"polished":true,"radius":0.002}}`.

Use a separate setting for each section. Read missing fields at their
defaults and a missing setting as an empty object. Distances use metres,
angles use radians, percentages use fractions and choices use names.
Resetting the last changed field removes the tag. Disabled fields keep
their values, so check the controlling switch in your helper too.

If a saved value no longer fits a field, the row shows the default.
Hover over the field for an explanation. Edit the field to replace the
saved value. Opening the panel leaves the scene unchanged.

Scripts can read or replace the whole string with
`operandi.render.rendererSetting key:finishes` and its `value` argument.
Keep the map for these fields separate from any other renderer data.

## Keys

```toml
[[keymap]]
line = "block_shop.blockout"   # what the key runs
chord = "Ctrl+Shift+Alt+N"     # as the Input Map writes it
layout = "Model"               # optional: only in the layout of this name
panel = "view"                 # optional: anywhere view itemsList meshStack channelsList
modes = "polygon,edge"         # optional: vertex edge polygon item
tool = "idle"                  # optional: any idle live
active_tool = "Bevel"          # optional: only while this tool is active
```

**A kit never takes a key that is in use.** If Operandi or the person
already uses the key where yours would work, yours stays off. That holds
later too: when someone gives your key to something else, yours steps
aside, and it comes back if they free the key again. If two kits want the
same key, the kit whose folder comes first by name has it.

Most plain keys are taken, so pick one with several modifiers, or bring no
key and let people choose. **Escape** can't be a kit's key.

Every command of your kit has a row in the Input Map, so people can give it
a key without your help. The row has the name your button, menu entry or
`label` gives the command, with your kit's name.

The [Input Map](../interface/input-map.md#keys-from-kits) lists every
kit's keys, with what holds a taken one and a button to pick another.

A menu entry shows its key when it names its line in `shortcut`:
`"shortcut": "block_shop.blockout"`.

`key` in `[[menu]]` is still read and not used. It doesn't turn into a key
by itself.

## When something is wrong

One bad form, picture or key doesn't stop the rest of the kit. The Kit Manager
(**System > Kits…**) shows each one as a **Problem** with the file or key
and the reason.

## Hiding a kit's additions

People can keep a kit on and leave its additions out, with **Show in
Operandi's panels and menus** in the Kit Manager or
`operandi.kit.showInInterface id:block_shop show:false`. Your commands,
your panels and the **Kits** menu still work then, so don't make a form
the only way to reach something.

## Related

- [Kit menus and panels](ui.md)
- [Kit commands](commands.md)
- [kit.toml reference](manifest.md#form)
- [The Form Editor](../interface/form-editor.md)
