<!-- help-ids: operandi.key.bind, operandi.key.unbind, operandi.key.query, operandi.key.exportMap, operandi.key.importMap, operandi.key.conditional, operandi.view3d.toggle ; template: concept ; since: 0.1.0 -->
# The Input Map

The **Input Map** is where you change Operandi's keys. Open it from
**System > Input Map…**. Every action has a row with its key, and any action
can have more keys besides, each working in its own place.

## One key, different jobs

The same key can do different things depending on where the pointer is,
the selection mode and whether a tool is active. **L** selects a loop in
Vertex, Edge and Polygon mode, adds a Locator in Items mode, and adds a
Locator in any mode while the pointer is over the **Items list**.

When more than one key could run, the most specific one wins:

1. a key for one tool,
2. a key for a panel (over a view, over the **Items list**),
3. a key for some selection modes or tool states,
4. a key that works everywhere.

So a panel's key never fights the app-wide key it shares a letter with:
over that panel it wins, everywhere else the app-wide key runs.

## Change a key

1. Find the action. Type part of its name or a key (**Shift+X**) in the
   search box, or click **Find by Key** and press the key.
2. Click its shortcut and press the new keys. **Esc** cancels.
3. Click **Save Input Map**. Nothing changes until you save.

**Clear** takes the key away; **Reset** puts the factory key back.

## Look at it by key

Under the search, **View** switches between **By Action** (a row per
action) and **By Key** (a row per key, with everything it runs and where).
In **By Key**, click a command's name to jump to its row.

The **Modifiers** chips (**Ctrl**, **Alt**, **Shift**, and **Cmd** on a
Mac) show only keys with exactly those modifiers: turn on **Ctrl** and
**Alt** to see every Ctrl+Alt key. In **By Key**, **Show Unmapped Keys**
also lists the keys that run nothing with those modifiers, so you can
find a free one.

## Add another key

1. Click **+** at the end of the action's row.
2. Press the key you want.
3. Choose where it works: **Anywhere**, **Over a 3D or UV view**,
   **Over the Items list** or **Over the Mesh Stack**; which selection modes; and whether a tool must
   or mustn't be active. The modes the action can't work in are greyed.
   With **While a tool is active**, a second list picks **Any tool** or one
   tool: the key then works only while that tool is on, and wins there
   over the same key's other jobs. One key can do something different in
   each tool.
4. Read the lines under the pickers. They say what the key already does
   there, and which key wins.
5. Click **Add Key**, then **Save Input Map**.

The extra key shows under the action's row with where it works. Click
**Remove** to take it away. A key that works over one panel also has
**Reassign as Global**: it then works anywhere, and an app-wide key it
would clash with loses that key. As with every change here, nothing is
kept until **Save Input Map**.

## Tap and hold

One key can do one thing when you tap it and another while you hold it. The
two are set apart, so changing one leaves the other. A hold reads **Hold Q**
in the list. Two rows are always holds: click the shortcut and press the
key, as for any row.

| Row | Starts on | While you hold it |
|---|---|---|
| **Suspend Tool** | **Hold Q** | Pauses the tool so you can select; letting go brings it back |
| **Show Dynamic Toolbox** | **Hold Space** | Shows the [Dynamic Toolbox](form-editor.md#dynamic-toolbox) |

So to drop tools with Space, put **Drop** on **Space** and clear **Mini
Properties** or move it. **Hold Q** still pauses the tool and **Hold Space**
still shows the toolbox.

Any tool can have a hold too, on any key:

1. Click **+** at the end of the tool's row, **Rotate** for example, and
   press the key, such as **W**.
2. Choose **While held** beside the key.
3. Click **Add Key**, then **Save Input Map**.

A tap of **W** is still **Move**. Hold **W** and you have **Rotate** until you
let go; then the tool you had before comes back.

- A key with a hold does its tap when you let go, because until then it may
  be a hold. Clear the hold and the key acts on the press again. **Drop** on
  the same key as **Suspend Tool** always acts on the press.
- It counts as a hold after about a fifth of a second. For a tool or the
  pause, a click in the view makes it a hold at once.
- To add and take away with one hand, give **Suspend Tool** extra keys with
  **+**, such as **Shift+Z** and **Alt+Z**. Press the modifier first.
- On a Mac, a hold can't use **Cmd**.
- **Key Toggles** in **Preferences > Input > Keys** turns every hold off.

## Give any command line a key

A key can run any command line, not only the actions listed in the Input
Map: a command with its arguments filled in, say.

1. Run the line once, or find it under **Commands** in the **Command
   History**.
2. Right-click its row in the **History**, **Results** or **Commands** tab
   and choose **Map Command to Key…**. The Input Map opens with the Add Key
   form waiting for a key.
3. Press the key, pick where it works, then click **Add Key** and **Save
   Input Map**.

To reuse a command in a script, click its History row, then right-click
the Command field at the bottom and choose **Copy Command**. This copies
the whole line, including any edits you made in the field.

Lines with keys of their own show at the end of the Input Map's list. The
key an **Assign Key…** button gives a line shows there too.

Scripts can do the same with **operandi.key.bind** (add
`activeTool:Bevel` for a key that works only in that tool, or write the key
as `Hold+W` for a hold), take a key away with
**operandi.key.unbind**, and ask what a key does with
**operandi.key.query**. These save the Input Map straight away.

## One key to flip a view setting

Some actions have no key at first, so you can pick your own.
**Toggle Orbit Selected** is one: it turns **Orbit Selected** on or off
in the active view (the same check box as in **Viewport Properties >
Drawing and Control**), and the status line says which. Find it in the
Input Map and give it a key.

Any other on/off row of **Viewport Properties** can have a key the same
way: give a key the line **operandi.view3d.toggle setting:showLights** (the
name after `view3d.` in the row's command). A row that isn't on/off,
such as **Point Size**, can't be flipped and nothing changes. **Show
Grid** is the one exception: `setting:showGrid` switches it between
**Always** and **Never** (from **Inactive Work Plane** it goes to
**Never**).

## One key, a command by selection

A **conditional command** runs a different command line depending on the
selection mode and how many things are selected: **Flip** with polygons
selected and **Frame Selection** otherwise, say.

1. Open **Conditional Commands** near the bottom of the Input Map and click
   **Add Conditional Command**.
2. Give it a name, then write its cases, one per line. Each is
   `modes count => command`, and the first that fits runs:

   ```
   polygon 1+ => Flip
   any => Frame Selection
   ```

   Modes are `vertex`, `edge`, `polygon`, `item` (several with commas), or
   `any`. The count is `0`, `3`, `1+` or `2-5`; leave it out for any
   count. It counts selected vertices, edges or polygons in those modes,
   and selected items in Items mode. A case Operandi can't read shows in
   red, and **Save Input Map** waits until it's fixed.
3. Click **Key…** and press its key, then **Add Key** and **Save Input
   Map**.

The key runs **operandi.key.conditional** with the command's name, so you
can also bind that line yourself. Key map files don't carry conditional
commands yet.

## Make any key a modifier

Any key can work like Shift or Alt. Hold it and press another key, and
Operandi runs the key that names both: **D+W**, say, or **Space+Shift+E**.

1. Open **Modifier Keys** near the bottom of the Input Map and click
   **Designate Modifier**.
2. Press the key, on its own (Escape can't be one).
3. Give actions keys that use it: hold it while you record, and it goes
   into the key's name first. Then **Save Input Map**.

A modifier key runs nothing on its own, so any keys it had stop working
while it's a modifier. Click it in the list to make it an ordinary key
again. If keys still use it, Operandi says how many and waits for
**Remove Anyway**; those keys stay but do nothing until it's a modifier
again.

## When two keys clash

Two keys clash when they're as specific as each other and can run on the
same key press: **R** for both **Move** and **Scale**, say. Operandi warns
you, marks the key in orange with ⚠, and keeps both. Where both apply,
your own key runs instead of the factory one. Click **Remove it from …**
to take the key off the other action, **Keep Both** to close the warning,
or **Undo** to put your action's key back.

Only a key Operandi can't use blocks **Save Input Map**: one it can't
read, or one the **File** menu keeps. Those show in red.

## Give a kit's command a key

The commands of the [kits](../scripting/kits.md) that are on have rows too,
after Operandi's own actions. Each shows its name with the kit in brackets:
**Nailgun (keKit)**. A button with set values also shows the line it runs.
Search for the name, the kit or the command itself (**kekit.nailgun**),
then set the key as for any action. It can be a layout's own key as well.

Turn a kit off and the keys you gave its commands stay in the list, marked
as not there now. They work again when the kit is back; **Clear** takes one
away.

## Keys from kits

A kit(../scripting/kits.md) can bring keys for its commands. They come
last: a kit's key works only while nothing else uses that key in the same
place. The Input Map lists them at the end, under each kit's name. A key
in grey isn't used; next to it is why, such as the action that has it.

- **Assign…** lets you press a key of your own for that command.
- **Turn Off** stops the kit's key. **Turn On** brings it back.

These two buttons work at once, without **Save Input Map**. Give a kit's
key to something else and the kit's steps aside by itself.

## What gets saved

Operandi saves only the keys you changed, added or took away. Keys that
new versions add arrive by themselves, unless one would clash with a key
of yours: then yours keeps it and the new one starts without a key.

A layout can have keys of its own, which work only in that layout. Pick
**This layout** under **Keys for**. Extra keys are always global.

## Share your keys

**Export Key Map…** saves the keys you changed, added or took away to a
file. Give it to a friend, or keep it for a new computer.

**Import Key Map…** lays a key map file over your keys. Where one of its
keys clashes with one of yours, the file's key wins and yours starts
without a key. The status line says how many keys changed. Nothing is
kept until you click **Save Input Map**; **Cancel** throws the import
away.

Key map files hold the global keys only. A layout's own keys travel with
the layout.

### Bring your keys from another app

**Import Key Map…** also reads the key maps of the app whose command names
Operandi follows: your own key map file from its preferences folder, or a
`.cfg` file exported from it. The Input Map opens with the keys laid over
yours and an **Import report** above the buttons. It lists how many keys
came across, which keys of yours they replaced, and every entry left out,
grouped by why: a panel Operandi doesn't have yet, a mouse button, a
command or tool Operandi doesn't have, a script or form, a key for one
layout or one spot in a panel. **Copy Report** puts it on the clipboard.
Click **Save Input Map** to keep the keys, or **Cancel**.

### Key maps that load at every start

Click **Key Maps Folder** to open the folder. Every key map file you put
there loads each time Operandi starts, in name order, on top of the
factory keys. Your own changes in the Input Map sit on top of those. Take
a file out of the folder and its keys go at the next start.

**Reset All to Defaults** goes back to the factory keys plus the files in
that folder.

Scripts can export and import with **operandi.key.exportMap** and
**operandi.key.importMap**. With the Input Map closed, an import is saved
straight away.

## Related

- [Keyboard shortcuts](../reference/keyboard-shortcuts.md): every factory key.
- [Pie menus](pie-menus.md): give a pie a key.
- [Items list](../panels/items-list.md)
