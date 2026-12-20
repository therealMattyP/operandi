# Channels panel: hands-on checklist (CHL-xx)

Start: a new scene with a cube selected in Item mode. Open **Layout** >
**Palettes** > **Channels** (or **+** > **Data Lists** > **Channels**).
Sections 5 to 8 need the other build lanes; skip what isn't merged yet.

## 1. The list
1. The cube's item row is bold. Under it: **Position (Cube)**,
   **Rotation (Cube)**, **Scale (Cube)**, then the other channels.
2. Columns read **Name | Value | S | Source**. Drag a column divider: it
   resizes.
3. Select a second item: the list switches. Turn on **Lock**, select a
   third: the list stays. **Load** adds the selection to it.
4. **Anim** shows only animated channels; **Xfrm** and **Item** hide their
   groups; **Options** > **Flat List** drops the item rows;
   **Show Merged** makes one row per channel for all listed items.
5. **F** opens a search; typing narrows the rows.

## 2. Selecting
1. Click a channel name: it highlights. **Shift**-click a second: the range.
   **Control**-click adds or removes one.
2. Click an item or Position row: all its channels highlight.

## 3. Keys and values
1. Click the light in **S** on a channel: it turns red (a key). Click it
   again: the key stays.
2. Click the value, type a number, **Enter**: it changes; **Undo** takes it
   back in one step. **Esc** cancels. Dragging over a value doesn't scrub it.
3. With merged rows and different values, the cell reads **(mixed)**.

## 4. Drag to the Schematic (CHL-103)
1. Open the **Schematic**. Press on the name **Position X** in the Channels
   panel and drag over the Schematic: a faded name follows the pointer.
   Let go: the item shows there with a **pos.X** port.
2. Select **Rotation Y** and **Scale Z**, drag **Rotation Y** onto the
   Schematic: both ports appear.
3. Drag from an unselected row while others are selected: only that row
   goes, and the selection stays.
4. Press on the value or light and drag: nothing is picked up.
5. A press and release with no movement is a plain click: it selects.
6. Drag a row and let go over the Channels panel itself or empty space:
   nothing happens, no ghost left behind.

## 5. Drag to Groups (CHL-101)
1. Make a pass group (Groups panel). Drag a channel name onto one of its
   rows: the row is outlined; let go: the channel joins its **Channels**.

## 6. Row menu and keys (lane E)
Right-click a name or **S** dot: the menu lists Cut/Copy/Paste, the panels,
Lock, keys, Remove Value / All, Select Input / Output Items, Add Channel to
Schematic. Entries that can't apply are greyed. Try **I**, **O** and **S**
over the panel.

## 7. Value editors and greying (lane B)
Booleans flip on one click, choices open a list under the cell, text types
in place, item links open a filtered picker. Locked and driven channels are
greyed and refuse edits.

## 8. User channels (lane C)
Click **(add user channel)**: the dialog creates one. Its row menu edits,
changes the type, deletes; built-in channels grey those entries.

## 9. v1.1 parity pass (CHL-130..226)
1. The header shows icon buttons (placeholders until the studio icons
   land): padlock, Load Selected, Group Members, Animated Only, Transform,
   Item Channels on the left; gear and funnel on the right. A toggled one
   has an orange frame; the funnel turns orange while search is open.
2. The Name heading reads the cube's name; select two items: "Cube, etc.".
3. Click **(add position)**: a **Position (Cube) (2)** node appears above
   the cube's own Position, with its own X/Y/Z. Change its X: the cube
   moves. **Undo** removes the entry. Right-click the node: **Reset
   Transform** zeroes it, **Delete Transform** removes it. Gear > **Show
   Add Transform Entries** hides the add rows.
4. Values are flat text; click a selected row's value to type in it.
5. Key a channel: the S mark is red; move the time: green. Hover the mark:
   words.
6. Link two channels (Channel Links): the driven value is blue; its **+**
   lists "From ..."; the driver lists "To ...".
7. Double-click **Position Y**: X, Y and Z select.
8. Right-click a heading: untick **Source**: it goes; tick it back. Drag
   **S** left of **Value**: they swap.
9. Drag in a Haul cell with each mouse button, up/down and sideways: the
   cell shows the button and arrow. Right-click: Clear This / Clear All.
10. Pick a group in the Groups panel, turn on **Group Members**: its
    members list.
11. **Esc** over the panel clears the item selection.
