<!-- help-ids: Render Passes, operandi.passGroup.create, operandi.passGroup.delete, operandi.passGroup.rename, operandi.passGroup.current, operandi.passGroup.addChannels, operandi.passGroup.removeChannels, operandi.passGroup.addItems, operandi.passGroup.removeItems, operandi.passGroup.exportCsv, operandi.passGroup.importCsv, operandi.pass.create, operandi.pass.duplicate, operandi.pass.delete, operandi.pass.rename, operandi.pass.uniqueNames, operandi.pass.move, operandi.pass.sort, operandi.pass.activate, operandi.pass.setRender, operandi.pass.setValue, operandi.pass.clearValue, operandi.pass.render, operandi.pass.record, operandi.pass.fromItems, operandi.pass.snapshot, operandi.passCombo.categories, operandi.passCombo.add, operandi.passCombo.addCross, operandi.passCombo.remove, operandi.passCombo.setRender, operandi.passCombo.toGroup ; template: panel ; since: 0.1.2 -->
# Render passes

Render passes render one scene several ways: colourways of a product, a day and a night lighting, a set of variants. Instead of saving a copy of the scene for each, you keep one scene and store what differs in **passes**.

A **pass group** holds a list of channels: any value you can set, such as an item's position or visibility, a light's intensity or a material's colour. Each **pass** of the group stores its own value for some of those channels. A channel a pass stores nothing for **inherits** the base: the value the scene has with no pass of the group active.

Open the panel with **Render › Render Passes**.

## Make a pass group

1. Click the labels of the channels you want in Properties or the Channels panel (Shift-click adds more).
2. In the Render Passes panel, type a name next to **New Group** and press it.
3. Press **+ Pass** for each pass you want.

More channels can join later: select them and choose **⋯ › Add Selected Channels**. **⋯ › Remove Selected Channels** takes them out again, and so does a channel label's right-click menu.

## The List view

**List** at the top of the Render Passes panel shows every pass group as a list, without values: each group with its **Passes**, **Items** and **Channels** under it. Use it to see at a glance what a group is made of, and to fill it: drag items from the Items list or the 3D view, or channel labels from Properties or the Channels panel, onto a group. **Passes** shows the table with the values again.

The List view works like the pass groups in the Groups panel, described next.

## Channels and items in the Groups panel

Every pass group also shows in the **Groups** panel, below the item groups, with three parts under it:

- **Passes**: click a pass to activate it; its eye shows the active one, and clicking that eye again deactivates the group. **(add pass)** makes a new pass and activates it. Double-click a pass to rename it; right-click it to duplicate or delete it.
- **Items**: the group's own list of items. Right-click **Items** for **Add Selected Items**, **Add Selected Items with Visibility** (the items and their Visible channel, so passes can show or hide them), **Remove Selected Items**, **Remove Selected Items and Their Channels** and **Remove All Items**. Click **Items** to select them. Right-click one item to take it out, with or without its channels.
- **Channels**: the channels the passes override, each shown with the item it belongs to (`pos.X  Cube`). Right-click **Channels** for **Add Selected Channels**, **Remove Selected Channels** and **Remove All Channels**; right-click one channel to take it out.

You can also drag: items from the Items list or the 3D view, or channels by their label in Properties or the Channels panel, and let go anywhere on a pass group's rows. Items join its Items, channels its Channels; the group is outlined while you hover it. Dragging a selected channel's label brings every selected channel.

Being in Items changes no value by itself. The group's items are what **Channels ▾** in the Render Passes panel lists next to the selected items, and what **Passes from selected items** uses when nothing is selected. Taking a channel out drops what every pass stores for it; with a pass active, the channel goes back to its base value.

**New Pass Group** on the Groups panel's tool row makes a pass group from the selected channels and items. The Render Passes panel's **⋯** menu has **Add Selected Items** and **Remove Selected Items** too.

From a script: `operandi.passGroup.addItems items:Cube,Sphere` (`channels:visible` adds those channels of each item too), `operandi.passGroup.removeItems items:Cube` (`channels:true` takes their channels out as well, `all:true` empties the list), and `operandi.passGroup.create ... items:Cube`.

## The table

The table has one column per pass and one row per channel. A value is bright when the pass stores it and dim and italic when the pass inherits the base. Hover a channel's name to see its base value.

- **Active**: exactly one pass of the group is active. Click a pass's dot to activate it; its values go into the scene. Click it again to deactivate the group, which puts the base back.
- **Render**: whether **▶ Render** includes the pass.
- **Click a value** to type a new one, then press Enter. It goes into that pass; the active pass doesn't change. Esc cancels.
- **Right-click a value** for a choice list (for channels with fixed choices), **Clear (Inherit Base)**, **Set This Value on the Whole Row**, and **Copy** / **Paste**.
- **Double-click a pass's name** to rename it. Right-click it to activate, duplicate, move, render or delete it.

While a pass is active, an edit you make anywhere (in Properties, in the 3D view, from a script) to one of the group's channels goes into that pass, not into the base. Switch to another pass and back to see it kept.

The **Filter** field narrows the rows to channels whose name contains the text, or the columns to passes whose name does. **overrides only** hides channels no pass stores; **differences only** hides rows where every pass shows the same value. **⋯ › Passes as Rows** turns the table on its side; **⋯ › Highlight Differences** marks values that differ from the base.

Every change is one undo step, and the passes are saved with the scene.

## Render all passes

**▶ Render (n)** renders every pass whose **Render** box is ticked, one after another, one picture each, named `Render_<pass>.png` in the project's renders folder (or Pictures › Operandi Renders without a project). The number on the button is how many pictures that is. The pass that was active before comes back at the end, and the batch leaves no undo step.

**Frames** next to **▶ Render** renders each pass over the current frame range instead of one still: every frame of the first pass, then every frame of the next, named `Render_<pass>_0001.png` and so on. The time you were at comes back at the end. This works for combinations too.

**Stop** ends the batch after the picture being rendered.

The Render window's **Pass** list then shows the passes the strip holds: pick one to see its renders only.

From a script: `operandi.pass.render` with `group:`, `passes:` (names or ids), `folder:`, `name:`, `format:png|exr`, `samples:`, `width:` and `height:`; `frames:true` renders the current frame range, `start:` and `end:` another range.

## Combinations

**Combinations** at the top of the panel switches to the second view. Every pass group is a **category**, every pass of it an option, and a combination picks one pass from each category: a body, a finish and a lighting, say.

- Tick the groups that take part under **Categories**.
- **Add Cross Product** adds every combination. Or pick one pass per category and press **Add Combination**.
- Tick the combinations to render and press **▶ Render**. Each picture is named after its combination (`Render_Body + Red + Studio.png`).
- **To Pass Group** writes the ticked combinations as real passes of a group (Combinations, unless you type another name). Each one holds what its chosen passes hold, so the table shows and edits them like any pass. Running it again replaces passes of the same name. That group is an **output** and stays out of the categories.

Combinations go by pass name, so two passes of one group with the same name are refused. **⋯ › Make Pass Names Unique** renames them.

## More tools

- **Rec** (next to **+ Pass**, `operandi.pass.record`): while on, the button is red and counts the channels added; every channel you change joins the group. With a pass active, the old value stays the base and your change goes into the pass, as if the channel had been a member all along. Selection, locks and labels are never added. Rec stops when Operandi quits.
- **⋯ › Passes From Selected Items** (`operandi.pass.fromItems`): one pass per selected item, named after it, showing that item and hiding the others. The items join the group's Items; with nothing selected, the group's Items are used. Passes the group already has hide the new items too, so a group of products grows without breaking.
- **⋯ › Snapshot** (`operandi.pass.snapshot`): a new pass, in a group called Snapshots, holding the current values of the selected channels and the selected items' position, rotation and scale.
- **⋯ › Export CSV…** and **⋯ › Import CSV…** (`operandi.passGroup.exportCsv`, `operandi.passGroup.importCsv`): one row per channel, one column per pass. On import an empty cell or `~` leaves a value alone and `!` clears it, so you can change three numbers in a spreadsheet and import only those. Import first shows what would change; **Import** applies it as one undo step and makes the passes the file names but the group doesn't have. From a script, `dryRun:true` reports what would change and `create:true` makes missing passes.
  - **⋯ › Export CSV for Excel (Semicolons)…** (`semicolon:true`) writes semicolons and decimal commas, which a spreadsheet set to German opens as columns. Import reads both kinds.
  - A channel is found by its item's id, and when that item isn't in the scene (a CSV from another copy of the scene) by the item's name in the label column (`Cube › pos.X`) or as `Cube:pos.X`.
- **⋯ › Shared Channels** lists channels that are in more than one group. Such a channel takes the value of whichever group's pass was activated last.

Render passes follow the behaviour of Leonard Billeke's PassMonkey kit (MIT licence).
