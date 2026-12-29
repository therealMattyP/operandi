<!-- help-ids: Vertices, Edges, Polygons, Items, select.nextMode, Toggle Item Mode, select.drop ; template: concept ; since: 0.1.0 -->
# Selection modes

Most tools work on what is selected. The selection mode says what a click picks: points, edges, polygons, whole items, centers or pivots.

![One polygon of a sphere selected with a click](../images/select-click.png)

## The modes

| Mode | Key | A click picks |
|---|---|---|
| **Vertices** | **1** | a point |
| **Edges** | **2** | an edge |
| **Polygons** | **3** | a polygon |
| **Materials** | **4** | every polygon with the same tag (material, part, smoothing group or selection set; pick which in the **Select** tab) |
| **Items** | **5** | a whole item |
| **Center** | **7** | an item center |
| **Pivot** | **6** | an item pivot |

The buttons are at the left of the **Mode bar**. **Select Next Mode** (**Ctrl+Shift+Space**, or **Control+Shift+Space** on a Mac) steps through **Vertices**, **Edges** and **Polygons**. **Shift+Space** (**Toggle Item Mode**) switches to **Items**, and from **Items** (or **Center** or **Pivot**) back to the last of **Vertices**, **Edges** or **Polygons** you used (**Polygons** if you haven't used any yet).

The pointer shows the mode too. Over a 3D or UV view, **Vertices**, **Edges**,
**Polygons** and **Materials** turn it into a crosshair with a small dot,
line, square or checkered patch beside it. The crosshair's open middle is the
spot you click. **Items**, **Center** and **Pivot** keep the plain arrow.

With a tool or brush on, the pointer is four small wedges instead, in every
mode. It turns into the arrow over one of the tool's handles or a point you
placed with the Pen, and hides while you hold the left mouse button.

**Vertices**, **Edges** and **Polygons** each remember their selection. The
view highlights the current mode's selection. For example, select two vertices
and switch to **Edges** to work on edges. Switch back to **Vertices** to see
the two selected vertices again.

Switching modes is an undo step. **Undo** goes back to the mode you were in, then to the edit before it, and **Redo** walks forward the same way. If you switch modes after an **Undo**, there is nothing left to redo. An open tool is dropped when you switch.

### Pick meshes from the keyboard

- **'** (**Swap Active and Background**) selects the visible meshes that aren't selected and drops the selected ones. Press it again to swap back. Hidden meshes are never picked up.
- With the pointer over the **Items list**, **Shift+1** to **Shift+9** select the first to the ninth mesh, and **Shift+0** the tenth. They count in the order the meshes were made, not the order the list shows. Only meshes count, hidden ones too.

### Space for the selection modes

To switch modes with the space bar, set **Space Bar** to **Drop Tool and
Change Mode** in **Edit > Preferences > Input**, under **Keys**:

- **With a tool on**, a tap of **Space** drops the tool. The selection and
  the selection mode stay as they are.
- **With no tool on**, a tap goes to the next mode: **Vertices**, **Edges**,
  **Polygons**, then **Vertices** again. From **Items** it goes to
  **Vertices**.
- **Shift+Space** drops the tool first too. Press it again to switch to
  **Items** and back.
- Holding **Space** still opens the
  [Dynamic Toolbox](../interface/form-editor.md#dynamic-toolbox).

**Space Bar** starts as **Mini Properties**: a tap shows or hides
[Mini Properties](../panels/tool-properties.md#mini-properties). The setting
follows the **Mini Properties** key if you move it to another one.

You can also change the keys themselves: put **Select Next Mode** on **Space** in **Edit > Input Map…** and give **Mini Properties** another key. Then **Space** steps through the component modes and **Shift+Space** goes to **Items** and back.

The first time **Space** opens **Mini Properties**, a note at the bottom of the view offers this:

- **Use Space for Modes** swaps the keys of **Select Next Mode** and **Mini Properties** (so **Mini Properties** moves to **Ctrl+Shift+Space**) and saves the Input Map.
- **Keep Mini Properties** leaves the keys as they are.

The note goes by itself after a few seconds and doesn't come back. Change the keys later in **Edit > Input Map…**.

Before you click, what a click would pick lights up under the pointer. In
**Items** mode the whole item lights up.

In **Items** mode a click on a camera, light or locator in the viewport
selects it too: click any line of its shape. Its shape is drawn over the
meshes, so it is picked even when a mesh is behind it. Only shapes the view
draws can be picked: turn on **Show Cameras**, **Show Lights** or **Show
Locators** in the view's options (**O**) to see them.

## Selecting with the mouse

| Do this | To |
|---|---|
| Click | Select what's under the pointer, and nothing else |
| **Shift**-click | Add to the selection |
| **Control**-click | Take it out of the selection |
| Drag across the mesh | Select everything the pointer passes over |
| Ctrl-click or Ctrl-drag | Remove the vertex, edge or polygon under the pointer, or across the drag path. Change the chord under **Preferences > Input > Mouse Actions > Remove from Selection**. Undo restores the whole stroke. |
| Right-drag | Draw a lasso; what is inside and in front is selected |
| Middle-drag | Draw a lasso that also selects what is hidden behind |
| Right- or middle-drag with **Select > Lasso Style > Within Selection** on | Keep only the selected elements inside the lasso, in front and behind (see below) |
| Right-click without dragging | Open a menu: with points, edges or polygons selected it starts with **Modeling Operations**, the operations for that mode (greyed where they don't apply to the selection, the reason in the tip), then the lasso options |
| **Shift**+right-click a vertex, edge or polygon | Add it and [everything between](between-and-paths.md) it and the last one you selected. With a tool on, nothing is added |
| Double-click an edge | Select its whole loop (**Shift** expands every selected edge, including the one you click) |
| Double-click a point | Select every point connected to it: its whole piece (**Shift** keeps the selection and completes every piece that has a selected point; **Control** on a selected point clears the selection) |
| Double-click a polygon | Select its whole piece. With polygons selected on several pieces, double-click one of those polygons to select all their pieces. |
| Double-click a point or polygon in a UV view | Select its whole UV island (**Shift** adds to the selection). With polygons selected on several islands, double-click one of those polygons to select all their islands. |
| Double-click an edge in a UV view | Select its edge loop, up to the UV island's edge. On a seam or a border, select the outline of that island (**Shift** adds to the selection). |
| **Shift+Ctrl**-click a second polygon (**Shift+Cmd** on a Mac) | Select the rectangle of polygons between the two |
| Click empty space | Clear the selection |

Clicking near several vertices selects every one you can see within reach of
the pointer, not just the nearest. **Shift**-click adds and **Control**-click
removes the same ones. To pick a single vertex in a dense mesh, zoom in, or make
**Preferences > Input > Selection > Selection Hit Size** smaller. An edge click takes only
the closest edge.

In a **Wireframe** view, a click reaches vertices and edges on the far side
of the mesh too. It selects every vertex within reach of the pointer, front
and back, or the edge closest to the pointer, whichever side it is on. Edges
that lie exactly on top of each other are selected together. **Shift**-click adds
and **Control**-click removes the same vertices or edges, front and back.
Clicks on polygons, and every click while **Shortest Path Mode** is on, pick
only what faces you. What a click will take lights up under the pointer
first. To click only what faces
you, set **Preferences > Input > Selection > Polygon Selection** to
**Frontface only** or **Always Raycast**. **No Raycast** makes clicks reach
the far side in every view style.

Paint drags in a **Wireframe** view reach vertices, edges and polygons on
both sides of the mesh, taking the closest edge at each spot. With the default **Polygon Selection** and
**Lasso: Ignore Shading Style** settings, either lasso button also reaches
both sides in Wireframe.

With no tool active, press **Esc** to clear the selection. In
**Vertices**, **Edges** or **Polygons**, press it a second time to deselect
every item and every row in the **Shader Tree** too. If no points, edges
or polygons are selected, or you are in **Items**, one press does it. The
pointer can be over the view, the **Items list**, the **Shader Tree** or
**Properties**. Each change to the selection is one undo step.

In **Items** mode the drags pick whole items, and they reach every item in
the view, selected or not:

- Drag from empty space across items to select each one you pass over.
  (Pressing on an item and dragging carries the selection to the
  **Items** list instead.)
- Right-drag a lasso to select the items it touches that you can see.
- Middle-drag a lasso to select the items it touches, hidden ones too.

## Lasso within the selection

Turn on **Select > Lasso Style > Within Selection** (or **Within Selection** in the lasso menu in the view) to narrow a selection down. A lasso then deselects every selected element outside it and keeps the ones inside, whether they face you or not, in shaded and wireframe views alike. Nothing new is added. **Shift** and **Control** lassos still add and remove as usual. Turn it off again for ordinary lassos.

## Tips

- With nothing selected, most tools work on the whole mesh. **Delete** with nothing selected in **Vertices**, **Edges** or **Polygons** mode deletes the whole active mesh, including hidden parts; **Undo** brings it back.
- Hidden points, edges and polygons don't light up under the pointer or get picked, so you can reach what's shown in the same place.
- In **Items** mode, **Shift+H** (**Hide Unselected**) hides the other meshes. Press **U** (**Unhide**) to show them again while keeping your selection.
- **Alt+1**, **Alt+2** and **Alt+3** turn the current selection into points,
  edges or polygons and switch to that mode.

## Related

- [Centers and Pivots](../modeling/center-pivot.md)
- [Select tab](select-tab.md)
- [Loops and rings](loops.md)
- [Interface](../interface/window.md): the **Mode bar**
