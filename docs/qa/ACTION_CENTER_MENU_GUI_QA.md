# Action Center menu: hands-on checklist (rule sheet v6, step 5)

QA build of branch `ac-rewrite-5`. Start: a new scene with a cube, Polygon
mode, one polygon selected, **Move** on.

## 1. The menu
1. Click **Action Center** under the view. Top to bottom it reads: (none),
   Automatic, Selection, Selection Border, Selection Center Auto Axis,
   Element, Screen, Origin, Parent, Local, Pivot, Pivot Center Parent Axis,
   a line, **Center ▸**, **Axis ▸**, a line, Item World, Item Local, Item
   Parent.
2. (none) is ticked. The button reads "Action Center" and is not lit.
3. **Center ▸** lists Automatic, Selection, Selection Border, Element,
   Screen, Origin, Parent, Local, Pivot, a line, **Part ▸**. **Axis ▸**
   lists Automatic, Selection, Element, Screen, Origin, Parent, Local,
   Pivot. Every entry has a tooltip.

## 2. The button's label
1. Pick **Pivot**: the button lights and reads "Action Center: Pivot".
2. Pick **Pivot Center Parent Axis**: "Action Center: Pivot · Parent Axis".
   In the menu both it and **Item Parent** are ticked.
3. Pick **Selection**: "Action Center: Selection".
4. **Axis ▸ Screen**: "Action Center: Selection · Screen Axis". The handle's
   arrows face the view; its place doesn't change.
5. Pick **Item World**: "Action Center: Pivot · Origin Axis".
6. Pick **(none)**: plain "Action Center", unlit.

## 3. One part at a time
1. Pick **Local**, then **Center ▸ Origin**: the handle goes to the world
   origin and keeps the cluster's axes. In **Center ▸** Origin is ticked;
   in **Axis ▸** Local is ticked.
2. **Axis ▸ Origin**: the arrows square up to the world; the handle stays.
   The button reads "Action Center: Origin".
3. From (none), **Axis ▸ Selection**: the centre stays in the middle of the
   selection's box and the arrows follow the selection. The button reads
   "Action Center: Automatic · Selection Axis".

## 4. Element in either list
1. Pick **Origin**, then **Axis ▸ Element**. Press a polygon: the arrows
   take its normal; the handle stays at the origin.
2. **Axis ▸ Origin**, then **Center ▸ Element**. Press an edge: the handle
   jumps to it; the arrows stay with the world.
3. Pick **Element**: both follow each press.

## 5. The same from everywhere
1. Open the Action Centers pie: the slot for the mode in force is marked.
   Pick another: the toolbar button and the menu's tick follow.
2. Command line: `action center item local`, `action center axis parent`,
   `action center center pivot`, `action center none`. Each does what the
   menu entry does.
3. Preferences > Defaults > Tool Settings: the two Default Action Center
   lists show None plus the Center list, and the two Default Action Axis
   lists show the Axis list, each ending in Last Selected. Set Component
   modes to Pivot and Parent, start a new scene: the button reads
   "Action Center: Pivot · Parent Axis".
4. Set both to Last Selected, pick **Item Local**, quit and reopen: Item
   Local is back.
5. Start **Flex** (Deform tab): the button shows the preset's Action
   Center (Selection Border); drop the tool and yours is back.

## 6. Items mode
1. Two turned cubes, Items mode, **Rotate**. **Item World**: each turns in
   place about the world's axes. **Item Local**: each about its own axes.
   **Item Parent** on a child: about its parent's axes.

## 7. Automatic follows the work plane
The work plane can only be changed with no tool on: drop the tool first.
1. Polygon mode, a polygon selected, **(none)**. Open **Work Plane…** and
   set **Plane** to **YZ**. Start **Move**: the handle's green arrow points
   along world X. Type Y 1 in Tool Properties: the polygon moves 1 m along
   world X.
2. Pick **Automatic**: the same axes. Pick **Origin**: the handle goes to
   the origin and its arrows are the world's again.
3. Pick **Automatic**, then **Axis ▸ Origin**: the handle stays in the
   middle of the selection, with the world's arrows.
4. Drop the tool. **Plane** to **XY**, **Move** again under **Automatic**:
   the green arrow points along world Z. Drop, **Reset / Automatic** in
   the Work Plane settings, **Move**: the arrows are the world's again, in
   every view.
5. Items mode, a turned cube, **(none)**, **Plane** **YZ**, **Rotate**: the
   green ring turns the cube about world X. With **Reset / Automatic** the
   rings add to the item's own Rotation values again.

## Right-click placement (UIC-320)

1. Polygon mode, a polygon selected, **Automatic**, **Move**. Right-click
   beside the model: the handle jumps there, no menu opens, nothing moves.
   Right-drag 200 px: the handle stays at the press. Left-drag the handle:
   the polygon moves.
2. Snapping on (vertices): right-click near a point: the handle lands on
   the point. **Screen**: it lands under the pointer, never on the point.
3. **Element**: right-click an edge: the handle goes to its midpoint and
   lines up with it; the selection stays.
4. **Selection**, **Local**, **Pivot**, **Origin**: a right-click does
   nothing, and no menu opens. Drop the tool: a right-click opens the
   context menu again.
5. **Linear** falloff on, **Automatic**: right-drag from A to B: the
   falloff's end is at A, its start at B, and the handle at A.
