<!-- help-ids: Select Through, componentMode.autoSelect ; template: concept ; since: 0.1.0 -->
# Select Through

**Select Through** lets you pick something new while **Move**, **Rotate**,
**Scale**, **Transform** or **Bridge** is on, without dropping the tool first.

## Turning it on

Press **;** (semicolon), or click its button, the first of the four small
switches just left of **Vertices** on the **Mode bar**. The button is lit
while it is on. It is off until you turn it on, and it stays as you left it.
To use another key, change **Select Through** in **Edit > Input Map…**.

## What a press does

With Select Through on and a transform tool on, in **Vertices**, **Edges**
or **Polygons** mode:

| You press on | What happens |
|---|---|
| a handle | the handle drags, as always |
| a point, edge or polygon of the mesh you are working on (the one holding the selection) | you select, just as with no tool on: a click picks it, a drag paints more on. Nothing moves |
| empty space, or another mesh | the drag moves the selection; the selection stays |

**Shift** adds and **Ctrl** removes, both for a click and for a paint drag
on the mesh. When you let go, the tool is back on the new selection. In
empty space **Shift** and **Ctrl** keep their usual tool jobs (**Shift**
continues the last move, **Ctrl** keeps the drag to one axis).

In **Items** mode:

| You press on | What happens |
|---|---|
| a handle | the handle drags, as always |
| an item that isn't selected | it becomes the selection, and the same drag moves it |
| something already selected | the drag moves the whole selection |
| empty space | the drag moves the selection; the selection stays |

**Shift**-press on an item adds it and **Ctrl**-press removes it.

The step you made before selecting something new is kept, as if you had
dropped the tool. Selecting and moving are separate undo steps.

With **Bridge** on, click or paint-select polygons or edges of the working
mesh, then press in empty space or use **Apply** to bridge the new selection.
Dragging in empty space still adjusts Segments. Selecting again keeps the
previous bridge and its settings ready for another pair.

## The other selection switches

Look just left of **Vertices**. The table lists the switches from left to right.

| Switch | Icon | When it is on |
|---|---|---|
| **Select Through** | Cube with a gold point | as above |
| **Lasso Partial** | Loop crossing a square | the lasso also takes edges and polygons it only partly covers (tap **8** to turn it on or off, or hold **8** while lassoing for just one lasso) |
| **Shortest Path** | Three connected points | **Shift**-click adds the element and the shortest path to it ([Between and shortest path](between-and-paths.md)) |
| **Auto Select** | Pointer with a sparkle | with nothing selected in **Vertices**, **Edges** or **Polygons** mode, a click on another kind of element switches to its mode and selects it |

**Auto Select** works only in **Vertices**, **Edges** and **Polygons** mode. In
other modes its button is greyed, and it is still on when you come back.
With something already selected, clicks work as usual. It acts on plain
clicks with no tool on.

## Related

- [Selection modes](selection-modes.md)
