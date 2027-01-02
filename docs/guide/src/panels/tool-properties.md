<!-- help-ids: Tool Properties ; template: panel ; since: 0.1.0 -->
# Tool Properties

**Tool Properties** shows the active tool's settings, under the toolbox
on the left. Every tool page in this guide lists its rows.

![Tool Properties while Bevel is active](../images/panel-tool-properties.png)

## What it shows

- The tool's name, with the selection mode it works in (**Bevel ·
  Polygon**).
- Its settings. A typed value updates the tool's result when you press
  **Return** or **Tab**, or click somewhere else; **Esc** puts the old
  value back. Dragging a field's arrows updates it as you drag;
  clicking the right arrow steps it up once, the left arrow down.
  After a drag, **Move**, **Rotate**, **Scale** and **Transform** keep
  showing its value. Dragging the same field again goes on from it, and a
  value you type replaces it.
  Fields take expressions, such as `250 mm` or `1 m/4`.
- A haul icon to the left of each number: drag on it with a mouse
  button to choose that button and direction for changing the value by
  dragging in the 3D view. See
  [Dragging tool values](../interface/hauling.md).
- Sections for the falloff and other layers the tool uses, when it has
  them. In the **3D view**, a falloff's points (a **Linear** falloff's
  start and end, a **Radial** or **Cylinder** falloff's center) snap to
  points, edges and polygons as you drag them while **Snapping** is on.
  A **Radial** or **Cylinder** falloff's **Solid Core** keeps that share
  of its radius at full strength; **Shape** eases over the rest (0%, the
  default, eases from the centre).
  While **Move**, **Rotate**, **Scale** or **Transform** is still open in
  a component selection mode, editing the falloff updates the latest
  transform on the mesh. You can drag a falloff handle or change a
  setting such as **Shape** before you drop the tool. Each released
  handle drag, committed property change, or change to the falloff stack
  is one **Undo** step. A field scrub counts as one change. While the
  transform stays open, **Undo** and **Redo** restore both the falloff
  and the matching mesh preview. If you undo the last of two drags,
  you can edit the falloff again to adjust the first drag from its
  starting mesh. **Drop Tool** keeps the session as one step.
- Its buttons: **Apply** (run once with these values), **Drop Tool** (keep
  the result and close the tool), **Cancel** (take the result back) and,
  where the tool has one, **Reset**. On a tool that waits for a click or a
  drag (the Cube, Sphere and Cylinder, Bend, Twist), **Apply** works while
  the tool is picked and not started yet: it runs the tool once with the
  values shown, as one undo step, and the tool stays ready for another.
  The Cube, Sphere and Cylinder each start from the size and position
  they finished with last time, so **Apply** makes the same one in the
  same spot; **Reset Tool Attributes** puts back the starting size at the
  origin. The copy tools (Mirror, Clone, Array, Radial Array, Scatter
  Clone, Radial Sweep) make their copies once and stay ready, so
  **Apply** again makes a second set; click in the view when you want to
  adjust the copies live. Polygon Slice cuts once along its **Start** to
  **End** line, which starts as the last cut you made. Once you have
  started the tool, **Apply** turns grey.
- Notes under the rows on how to use the tool.

Rows in grey aren't available right now; rest the pointer on one to see
why. With no tool active, the panel says so and shows nothing else.

## Tools remember their settings

Every tool remembers its settings from the last time you dropped it:
counts such as **Segments**, switches, check boxes, choice lists and
profiles. Amounts (distances, angles and sizes, such as **Inset** or a
**Move** offset) start at zero each time. For example, drop **Bevel**
with 3 **Segments**, **Group Polygons** off and an **Inset** of 10 cm:
the next **Bevel** has 3 **Segments** and **Group Polygons** off again,
and its **Inset** back at 0. The settings are kept after you quit and
start Operandi again, whichever scene you open. Picking a tool never
applies anything by itself.

**Cube**, **Sphere**, **Cylinder** and the other shapes in the
**Primitives** tab remember everything, numbers included, so **Apply**
can make the same shape again. Picking one draws nothing. Drag in the
viewport to draw a new one: the drag sets its position and size, and
the remembered segments, sides and other shape settings carry over.
Typing values into the panel before you draw only changes the panel;
click **Apply** to make the shape from those values without dragging.

**Control+D** (**Reset Tool Attributes**) puts the active tool's settings back
to their starting values, and the tool remembers those from then on. To
make every tool forget its settings at once, click **Reset All Tool
Settings** under **Preferences > Defaults > Tool Settings**.

## Fit a falloff to the selection

In the falloff section, click **Auto Size X**, **Auto Size Y** or
**Auto Size Z** to run a **Linear** falloff from one side of the
selection to the other. An axis with no depth keeps its current fit.
For **Radial** or **Cylinder**, click **Auto Size** to place the center
at the middle of the selection and set each radius to half its extent.

The fit uses your selected points, edges or polygons across the active
meshes. With no components selected, or in **Item** mode, it uses the
whole selected meshes. In component mode with **Symmetry** on, Auto Size
fits where the falloff reads its weights, reflecting points on the **−**
side of the plane onto the **+** side. Auto Size fits once. Click it again
after changing the selection, or click **Draw in View** to place the
falloff by hand.

## Mini Properties

**Mini Properties** is Tool Properties in a small floating panel over the
3D view, with the active tool's name at the top. Tap **Space** to show it
and tap **Space** again to hide it (holding Space opens the
[Dynamic Toolbox](../interface/form-editor.md#dynamic-toolbox) instead):

- **Tool bar in Compact or Collapsed**: the panel opens by itself when you
  pick a tool, and Space hides it or brings it back. If you hide it, it
  stays hidden for that tool and returns with the next tool you pick.
- **Tool bar in Open**: Space opens the panel as well as the **Tool
  Properties** under the tools, with the same rows. Change a value in
  either one. It stays open until you press Space again.
- **No tool on**: Space shows the selected item's **Name** and **Item
  Transform**, under the item's name. This works even with nothing picked
  in the view.

To open the panel only with Space, turn off **Auto-Show Tool Properties**
in **Preferences > Defaults > UI** (see
[Tool bar](../interface/tool-bar.md#settings)).

Drag the panel's top strip to move it, and its bottom-right corner to make
it bigger or smaller. It comes back where you left it, also after a
restart. A little of the view shows through its background.

The circle at the top right closes the panel. When the panel opened by
itself with a tool, the circle drops the tool too; to keep the tool, press
Space instead.

Click a number in the panel to type a new value. The field stays ready
for typing wherever you move the mouse, so you can move it out of the way
to see the number. **Enter** or **Tab** accepts it, **Esc** puts the old
value back, and a click elsewhere accepts it too.

Space is only the default key. To use another, change **Mini Properties**
in **System > Input Map…**; Space is then free for any
other action, such as **Select Next Mode**, which drops the tool or changes
the selection mode. Holding Space still opens the Dynamic Toolbox (its
[own row](../interface/input-map.md#tap-and-hold) in the Input Map). The first
time Space opens Mini Properties, a note offers to set those keys for you (see
[Selection modes](../selection/selection-modes.md#space-for-the-selection-modes)).

## Related

- [Interface](../interface/window.md): part 13 is Tool Properties
- [Bevel (polygons)](../modeling/polygon-bevel.md)
