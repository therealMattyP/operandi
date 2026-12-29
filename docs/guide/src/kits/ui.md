<!-- help-ids: operandi.kit.panelSet, operandi.kit.panelGet ; template: concept ; since: 0.1.0 -->
# Kit menus and panels

A kit can describe UI of its own as data (kit API 2): entries in a
**Kits** menu, panels with values and buttons, and
[views](views.md) for the layout. Operandi draws them
with its own form components; a kit never draws pixels itself. Both are
optional and checked as strictly as the rest of `kit.toml`.

`examples/kits/command_macro` has both: **Kits > Command Macro > Add
Pair** and a **Mesh Pair** panel.

## Menu entries

```toml
[[menu]]
path = "Kits/Command Macro/Add Pair"  # submenus, then the label; "Kits/" may be left out
command = "command_macro.pair"        # the line it runs
separator_before = true               # optional: a separator above it
key = "Ctrl+Shift+P"                  # optional, not used yet
```

- The entries of every kit that is on make one **Kits** menu, before
  **Help**. It is there only while some kit adds entries; entries come and
  go as kits turn on and off, without a restart.
- `command` is one of the kit's own `[[command]]`s or an Operandi command,
  with arguments. Another kit's commands are refused. The entry is greyed,
  with the reason in its tooltip, when the line can't run now.
- `[[menu]]` adds to the Kits menu only. A path starting with one of
  Operandi's own menus (`File/`, `Render/` ...) is refused; use a
  [form](forms-and-keys.md) for those.
- At most three submenus deep; the same path twice is refused.
- `key` is checked and kept but not used: a kit's keys come from
  [`[[keymap]]`](forms-and-keys.md#keys).

## Panels

```toml
[[panel]]
id = "pair"                 # letters and digits, starting lower case
label = "Mesh Pair"         # the window's title
status = "Ready"            # optional: a status line at the top
sections = ["Names", "Go"]  # optional: the order of the sections

[[panel.field]]
key = "first"               # also the argument it fills on a button's command
label = "First Name"
kind = "text"               # distance angle percent number count choice check text file
default = "Left"
section = "Names"           # optional: the foldable section it sits in

[[panel.button]]
label = "Add Pair"
command = "command_macro.pair"
section = "Go"
icon = "duplicate-item"     # optional: a built-in icon, by its icon-grid name
```

- A panel is a window of its own (a palette), listed under **Layout >
  Windows/Palettes** as `kit.<kit id>.<panel id>` while its kit is on. A
  window that was open opens again after a restart, or when its kit is
  turned back on.
- It also docks like any of Operandi's own panels: see
  [Docking a kit's panel](#docking-a-kits-panel).
- `operandi.panel.popover panel:kit.<kit id>.<panel id>` opens the panel
  as a popover near the pointer instead. Click outside it to close it. Click the circle in its title strip to pin it. A pinned
  popover stays open when you open another one, so several can float
  side by side. Run the line again to close it.
- A button runs its line, adding `key:value` for each panel value whose key
  is an argument of that command (a kit command's `[[command.arg]]`s, or an
  Operandi command's own arguments) and isn't on the line already. A
  `[[python.command]]` gets a choice as its index and a percentage as shown
  (50). A `[[command]]` or an Operandi command gets what its argument's type
  asks for: a `choice` the chosen name, a `percent` the fraction (0.5).
  Give the panel's choice the same names as the argument's.
- A button with `auto = true` isn't shown: the panel applies itself. It
  runs whenever you change one of the panel's values, once you let go of
  the mouse, so a dragged number runs it once.
- Fields: `count` takes `min` and `max` (default 0 to 1000); `choice`
  takes `choices` and its value is the index; angles are in degrees,
  percentages as shown. A `file` field is a text box with a **Browse…**
  button that fills in the path. Add `extensions` to filter by file type,
  `save = true` to pick a new file, or `folder = true` to pick a folder.
  A field can't be called `status`.
- A button that runs one of the kit's own commands is grey while the
  command can't run, with the reason in its tooltip. The kit decides when:
  see [Grey out or light a button](python.md#grey-out-or-light-a-button).
- A panel needs a field, a button or a status.
- **Sections:** a value or button with `section` sits in that foldable
  section, its values above its buttons; rows without one come first,
  under the status line. Sections follow the panel's `sections` list
  (which then names every section used), or the order they are first
  named. Click a section's bar to fold it; folds are kept across restarts.
- Buttons fill the field column with no label beside them. A button's
  `icon` is a built-in icon by the name the icon grid shows, drawn before
  its text; an unknown name shows the text alone.
- Values are kept when Operandi quits or the kit is turned off, and come
  back next time. See [Kept values](#kept-values).

## Docking a kit's panel

While its kit is on, a kit's panel is offered wherever Operandi's own
panels are:

- the **+** after a panel group's tabs, under **Utilities**. The panel
  becomes a tab of that group;
- the **Window** menu's list of panels;
- a viewport zone's panel menu, under **All Panels > Utilities**.

From there it drags, floats, docks and closes like any tab, and it is
saved with the layout. If its kit is off, the tab keeps its place and
says so until the kit is back. From a script or the command line, run
`operandi.panel.show kind:{Kit Panel <kit id>.<panel id>}`.

Kit authors don't need to do anything: every `[[panel]]` docks.

## Kept values

Operandi keeps the values of a kit's panels in `kit-panels.json` in its
data folder. They are back before the kit's Python starts, so a kit reads
them with `operandi.panel_get` like any value.

- Only values that differ from their default are kept, so a new version of
  a kit can change its defaults.
- A choice is kept by its name. If the kit names its choices while it runs,
  the kept one is chosen once the kit offers it.
- The status line and hidden fields start fresh each time.
- Buttons with `auto = true` don't run when values come back. A kit that
  needs to apply them does so when it starts.
- Removing a kit forgets its values.

The file is plain text. Set `remember = false` on a `[[panel.field]]` that
holds a password or a key, or a value that only means something while the
kit runs, such as a "connected" check:

```toml
[[panel.field]]
key = "token"
label = "Access Token"
kind = "text"
remember = false            # starts at its default every time
```

## A Preferences page

Settings people choose once, such as where a program is installed, belong
in the Preferences window. Each `[[setting]]` in `kit.toml` is one row of
the kit's own page, **Preferences > Kits >** the kit's name:

```toml
[[setting]]
key = "library"
label = "Library Folder"
kind = "file"
folder = true
hint = "Where the texture library is"

[[setting]]
key = "quality"
label = "Preview Quality"
kind = "choice"
choices = ["Draft", "Good", "Best"]
default = 1
section = "Preview"
```

Your Python code reads and sets them by key:

```python
folder = operandi.settings.get("library")
operandi.settings.set("quality", "Best")
```

- `get` gives the default from `kit.toml` until someone changes the row. A
  choice is its place in the list, counting from 0. `set` takes the place
  or the name.
- `set` refuses a value that doesn't fit the row, such as text for a
  number.
- Angles are in radians and percentages are fractions (0.5 is 50 %).
- A script or a key can set a row too: `pref.value kit.my_kit.quality Best`.
  With `?` in place of the value it answers what the row holds.
- **Reset Panel** puts the rows back to your defaults. Anything else your
  kit keeps with `operandi.settings` stays.
- The page is there while the kit is on. Turning the kit off keeps the
  values.

The rows and their fields are in the [kit.toml
reference](manifest.md#setting).

## Pictures in a panel

A `[[panel.image]]` shows a picture file under the panel's buttons, as
wide as the panel. It loads the file again whenever it changes, so a
program can keep writing its newest frame there.

```toml
[permissions]
folders = ["{cache}/my_render"]

[[panel.image]]
label = "Latest Frame"
path = "{cache}/my_render/frame.png"
```

PNG, JPEG, EXR and TIFF work. The file must be inside a folder that
`[permissions]` lists.

## Reading and setting panel values

| Command | Does |
|---|---|
| `operandi.kit.panelSet panel:<kit>.<panel> key:<key> value:<value>` | Sets a value; `key:status` sets the status line. Text is read as the field's kind (`0.5`, `true`, a choice's name or index). |
| `operandi.kit.panelGet panel:<kit>.<panel> [key:<key>]` | A query: one value as JSON, or every value and the status. |

A kit command can run `operandi.kit.panelSet` among its lines to show a
result on its panel's status line.

From Python, `operandi.panel_set(panel, key, value)` and
`operandi.panel_get(panel, key=None)` do the same. In the kit's own code
`panel` can be just the panel's `id`.

- `operandi.panel_choices(panel, key, names)` replaces a choice field's
  options. The selected index stays if it still exists. Otherwise the
  first option is selected. From the command line, set `<key>.choices`
  to a JSON list of options.
- `operandi.panel_hide(panel, keys)` hides the named fields. Their values
  still fill in button commands, and an empty list shows every field.
  From the command line, set `.hidden` to a JSON list of field keys.

## Picture views

Open the content arrow in a view area and choose the kit's view. Its buttons
and choices sit above the picture. When you narrow the view, the controls
wrap onto more rows. If the pane is also short, scroll over the controls to
reach the last row. Scroll over the picture to zoom, or click **Fit** to
show the whole picture again.

Some buttons are pickers, such as a renderer's object or matte picker.
Click one, and the pointer becomes a crosshair over the picture. Click
the picture to pick there. Hold Shift or Cmd (Ctrl) while you click if
the kit adds or removes with them. Press Esc or click the button again
to stop picking.

To make one, see [kit views](views.md).

## Stack views

Some kits show a stack of layers, such as a renderer's compositor. Open
the content arrow in a view area and choose the kit's stack view.

- Click a tab to switch groups. Right-click a tab for its commands, such
  as renaming or deleting it, when the kit offers them. Click a layer to select it, or click its
  triangle to show or hide its children.
- Drag a layer above or below another layer to reorder it. Some kits also
  let you drag entries such as render passes from another view into the
  stack. The drop line shows where the entry will go.
- Drag a number to change it, or click it and type a value. While you
  drag, the kit shows the value as it goes; letting go keeps it as one
  undo step.
- A column with an @ has a pick whip, as in After Effects: drag the @
  onto another layer to choose that layer, for example as a track
  matte. The layer under the pointer is framed.
- Right-click a layer to open its settings and commands. Click a
  setting's stopwatch to key the value at the current time. Click it
  again to remove its keys.
- Right-click the space under the rows or use the menus beside the tabs
  to add layers.

If the view has a timeline, click or drag the ruler to set the time.
Drag either end of a layer's bar to trim it, or drag the middle to move
it. Drag a diamond to move that key.

Some stacks show property rows with controls and key navigation. Use
**Previous key** or **Next key** to jump to a key. The diamond between
them sets or removes a key at the current time. With the pointer over
the stack, press **U** to toggle the rows that have keys. This applies
to the selected layer, or to all layers if none is selected.

## Related

- [Tutorial 1: your first kit](first-kit.md) and [Tutorial 2: a panel with Python behind it](python-panel.md)
- [Kit forms and keys](forms-and-keys.md)
- [Kit views](views.md)
- [kit.toml reference](manifest.md#panel)
