<!-- help-ids: Select All, Invert, Connected, Invert Connected, Grow, Shrink, Select More, Select Less, Convert to Vertices, Convert to Edges, Convert to Polygons, Boundary, Select Symmetrical, Lazy Selection, select.all, select.invert, select.connect, select.expand, select.contract, select.more, select.less, select.convert, select.boundary, select.symmetrical, select.lazyState ; template: panel ; since: 0.1.0 -->
# Select tab

The **Select** tool tab holds every command that changes the selection. Each button runs once on the current selection; its key is shown on the button.

![The Select tab, and one polygon of a sphere grown twice](../images/select-grow.png)

## Changing the selection

| Button | Key | What it does |
|---|---|---|
| **All** | **Alt+Shift+A** | Selects everything in the current mode. |
| **Invert** | **[** | Selects what wasn't selected, and drops what was. |
| **Connected** | **]** | Adds everything connected to the selection: the whole piece. |
| **Invert Connected** |  | Inverts the selection only inside the pieces it touches. |
| **Grow** | **Shift+Up Arrow** | Adds every neighbour of the selection, all the way round. |
| **Shrink** | **Shift+Down Arrow** | Takes away the selection's outer edge. |
| **More** | **Up Arrow** | Continues the pattern: adds the next element along the line through the last two you picked. Hold the key to keep adding elements. |
| **Less** | **Down Arrow** | Takes back the last element **More** added. Hold the key to keep taking elements away. |
| Convert buttons | **Alt+1**, **Alt+2**, **Alt+3** | Turn the selection into points, edges or polygons. |
| **Boundary** |  | Selects the edge round the outside of the selection. |
| **Boundary Edges** (key only) | **Ctrl+Alt+2** (**Cmd+Option+2** on a Mac) | From **Polygons** mode, selects the outline of the selected polygons. From **Vertices** or **Edges** mode, selects every open border. Its points are selected too, and you end up in **Edges** mode. |
| **Symmetrical** |  | Selects the mirror partners of the selection (with **Symmetry** on). |
| **Lazy Selection** |  | On: a click picks the nearest point or edge from further away. |

**Convert to Polygons** picks every polygon that has all its corners selected. From **Edges** mode, a corner counts when it's on any selected edge, so two edges of a triangle are enough, and so are two opposite edges of a four-sided polygon. If no polygon qualifies, the status bar says so. Your edges or points stay selected in their own mode, so press **2** or **1** to get back to them.

In **Vertices** and **Edges** mode, **More** walks on from the last element you picked, so pick two in the direction you want to go. At each point the walk decides like this:

- Where an even number of edges meet, it goes straight on. Points along an **Edge Slice** cut inside a polygon count too.
- Where an odd number meet, it turns toward the larger of the two polygons beside it, so it goes all the way round the cap of a cylinder. If both have the same number of corners, it turns left.
- At an open border it turns onto the border and follows it, corners included.

It stops when the next element is already selected. If you skip elements between your last two picks, **More** keeps skipping the same number.

These commands also work in a mesh layer that contains separate curves: a curve that isn't connected to your selection changes nothing. If your selection is on a curve, or on polygons connected to one, only **Select All** and **Invert** work. With nothing selected, **Boundary** needs every curve to be separate from the polygons.

The selection buttons and their keys (**Grow** and **Shrink** with **Shift+Up Arrow** and **Shift+Down Arrow**, **Select More**, **Select Less**, **Loop**, **Ring**, **Select All**, **Invert**, the Convert buttons and the rest) also work while **Move**, **Rotate**, **Scale** or **Transform** is active: the tool stays on, its handle moves to the new selection, and the next drag moves the new selection. With any other tool on they work too, from the buttons, the menus and their keys, and so do Lock, Hide, **Symmetrical** and the Symmetry menu's Symmetrize commands: what the tool has done so far is kept as its own undo step, and the tool starts again on the new selection. The Convert buttons, **Boundary** and **Boundary Edges** are different with [Bevel](../modeling/polygon-bevel.md) or **Edge Bevel** on: they keep the bevel and close the tool, so you see the converted selection at once. Press **B** to bevel it.

The rest of the tab has pages of its own: [Loops and rings](loops.md), [Between and shortest path](between-and-paths.md), [Select by shape](select-by-shape.md) and [Selection sets](selection-sets.md).

Two settings sit in the tab too: the lasso's shape (freeform, rectangle, circle or ellipse), and which polygon tag the **Materials** mode selects by.

## Related

- [Selection modes](selection-modes.md)
- [Loops and rings](loops.md)
