<!-- help-ids: Chamfer Edit, Poly Haul, Sketch Extrude ; template: tool ; since: 0.1.0 -->
# Chamfer Edit, Poly Haul and Sketch Extrude

Three more interactive polygon tools.

## The tools

| Tool | Key | What it does |
|---|---|---|
| **Chamfer Edit** |  | Edits an existing chamfer or bevel: its width and rounding. |
| **Poly Haul** |  | Pull, bevel, scale, split, remove, tear or slide whatever is under the pointer. |
| **Sketch Extrude** | **Alt+B** | Draw a stroke in the view; the selected polygons extrude along it. |

## Using Chamfer Edit

1. Select the polygons of a chamfer or bevel strip (or the two polygons on
   either side of it), in Polygon mode.
2. Pick **Chamfer Edit**. It works under any Action Center setting.
3. Drag anywhere in the viewport: **right** widens the chamfer, **left**
   narrows it. A drag with the right mouse button changes **Segments**,
   and with the middle button **Depth** (how round it is).
4. Or type **Offset**, **Segments** and **Depth** in the tool's panel.

| Option | What it does |
|---|---|
| **Offset** | How far the chamfer's borders move, measured from the sharp corner the chamfer replaced. |
| **Mode** | **Inset** moves the borders by **Offset**. **Width** moves them less, by an amount that depends on the corner's angle. On an even chamfer at a right angle, the chamfer gets wider by exactly **Offset**. |
| **Absolute Size** | **Offset** becomes the size itself instead of a change to it. With **Inset** on an even chamfer, 0.1 m puts both borders 0.1 m from the sharp corner, and 0 closes the chamfer into that corner. |
| **Segments** | How many polygons run across the chamfer. |
| **Source Segments** | How many polygons run across the chamfer you selected. |
| **Depth** | How round the chamfer is: 100 % is an arc, 0 % is flat, and below 0 % it bows inward. |
| **Swap Editing Side** | **Offset** moves the strip's two ends instead of its long borders, and **Segments** cuts it the other way. Works on one strip at a time, with **Source Segments** 1. |

If the chamfer's two sides are different sizes, they keep their proportions:
the larger one changes by the full **Offset** and the smaller one by its
share. The same goes for a ring, such as the one
[Bevel](../modeling/polygon-bevel.md) leaves around a polygon, and for several
chamfers selected together: the border point farthest from its sharp corner
moves by the full **Offset**, and everything else keeps its proportion to it.

With **Absolute Size** on, start by typing an **Offset**: at 0 the chamfer
closes up or gets very narrow.

Narrowing stops before the chamfer would close up; the status line says
so.

A [falloff](../deform/index.md) fades **Offset**: where it is at half
strength, the border moves half as far as it would without it. **Segments**
and **Depth** ignore it.

## Related

- [Polygon tab](index.md)
- [Selection modes](../selection/selection-modes.md)


## Using Poly Haul

Pick **Poly Haul**, choose a **Mode**, and drag on the mesh. Nothing
needs to be selected: only the point, edge or polygon under the pointer
changes, in any selection mode.

| Mode | Works on | Drag |
|---|---|---|
| **Offset** | a polygon | Up or down moves it. Sides that meet their neighbour squarely stretch; the others get new walls. |
| **Extrude** | a polygon | Up or down moves it, with new walls on every side each time. |
| **Bevel** | a polygon, edge or point | Right insets a polygon; up bevels an edge or point. |
| **Scale** | a polygon or edge | Left or right. |
| **Split** | a four-sided polygon or an edge | Click a polygon to cut it in half; drag left or right on it to move the cut. On an edge, the polygon is cut across from where you drag. |
| **Remove** | a polygon, edge or point | Click it. Removing an edge or point joins the polygons round it. |
| **Tear** | an edge or point | Pulls it loose from its neighbours. |
| **Slide** | an edge or point | Moves it along the edges beside it. |

A drag that starts off the mesh in **Offset**, **Extrude** or **Scale**
hauls the selected polygons instead.

## Haul again from the current result

With **Poly Haul** active, release the mouse and drag again to haul from
the current result. Each new haul keeps the previous edit as its own undo
step. You can also **Shift**-click to keep the current result.
In **Extrude** mode, dragging the same polygon again adds another step;
in **Offset** mode it just moves further.

While **Poly Haul** is active, the numeric keypad picks its **Mode**:
**0** Offset, **1** Extrude, **2** Split, **4** Scale and **5** Bevel. The
keys only change the mode; drag to use it. Drop the tool and they do their
usual jobs again.
