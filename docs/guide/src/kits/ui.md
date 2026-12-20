<!-- help-ids: operandi.kit.panelSet, operandi.kit.panelGet ; template: concept ; since: 0.1.0 -->
# Kit menus and panels

A kit can describe UI of its own as data (kit API 2): entries in a
**Kits** menu and panels with values and buttons. Operandi draws them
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
- Kits add to the Kits menu only. A path starting with one of Operandi's
  own menus (`File/`, `Render/` ...) is refused.
- At most three submenus deep; the same path twice is refused.
- `key` is checked and kept but not used yet: shortcuts come from the
  Input Map.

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
  Windows/Palettes** as `kit.<kit id>.<panel id>` while its kit is on. It
  can't be docked into a layout yet.
- `operandi.panel.popover panel:kit.<kit id>.<panel id>` opens the panel
  as a popover near the pointer instead. Click outside it to close it. Click the circle in its title strip to pin it. A pinned
  popover stays open when you open another one, so several can float
  side by side. Run the line again to close it.
- A button runs its line, adding `key:value` for each panel value whose key
  is an argument of that command (a kit command's `[[command.arg]]`s, or an
  Operandi command's own arguments) and isn't on the line already.
- A button with `auto = true` isn't shown: the panel applies itself. It
  runs whenever you change one of the panel's values, once you let go of
  the mouse, so a dragged number runs it once.
- Fields: `count` takes `min` and `max` (default 0 to 1000); `choice`
  takes `choices` and its value is the index; angles are in degrees,
  percentages as shown. A `file` field is a text box with a **Browse…**
  button that fills in the path. Add `extensions` to filter by file type,
  `save = true` to pick a new file, or `folder = true` to pick a folder.
  A field can't be called `status`.
- A panel needs a field, a button or a status.
- **Sections:** a value or button with `section` sits in that foldable
  section, its values above its buttons; rows without one come first,
  under the status line. Sections follow the panel's `sections` list
  (which then names every section used), or the order they are first
  named. Click a section's bar to fold it; folds are kept across restarts.
- Buttons fill the field column with no label beside them. A button's
  `icon` is a built-in icon by the name the icon grid shows, drawn before
  its text; an unknown name shows the text alone.
- Values start at the defaults when the kit is turned on, survive a
  **Reload**, and aren't saved.

## Reading and setting panel values

| Command | Does |
|---|---|
| `operandi.kit.panelSet panel:<kit>.<panel> key:<key> value:<value>` | Sets a value; `key:status` sets the status line. Text is read as the field's kind (`0.5`, `true`, a choice's name or index). |
| `operandi.kit.panelGet panel:<kit>.<panel> [key:<key>]` | A query: one value as JSON, or every value and the status. |

A kit command can run `operandi.kit.panelSet` among its lines to show a
result on its panel's status line.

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

Kit authors can set `settings_below = true` on a `[[view]]` to move its
choices and the **Fit**, **100%**, **To Render Window**, and **Region** controls
below the picture. The kit's buttons stay above it.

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

## Loom widget proof

The API 4 widget host draws a profile from a kit's form and overlay data.
The Loom test uses the same draw entry points as a kit palette and a
docked kit view, with a test callback in place of the installed worker.
Run it from the source checkout.

```sh
scripts/check-fast.sh kit_widget
```

The proof drags **Profile Knot** in a palette and moves it with the Up
Arrow after giving the knot focus. Each completed change in the proof
edits a light through the command registry and takes one undo step.
Wheel over one docked view to zoom its profile. A second view keeps its
own zoom. Losing focus or closing the surface cancels pending work.
After disabling Loom, the saved view slot shows the kit-off placeholder.

The widget uses logical points measured from the top left of its canvas.
Wheel input retains its point, line or page units and modifier state.
The host draws guides and hit regions inside the canvas clip. Kit
callbacks receive only the gestures declared for that widget. The
layout's grips and UI Build Mode remain host controls.
