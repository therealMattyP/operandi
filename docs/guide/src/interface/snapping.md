<!-- help-ids: Snapping Options, Snapping Toggle ; template: concept ; since: 0.1.0 -->
# Snapping

Snapping makes a dragged handle land exactly on something: a grid crossing, a vertex, the middle of an edge, and so on. Turn it on or off with **X**, or hold **X** while dragging to flip it for that one drag. Pick what it snaps to in the Snapping popover (**F11**, or Edit > Snapping > Snapping Options…).

## What it snaps to

Tick the types you want. When several are ticked, the candidate nearest the pointer on screen wins. **Grid** only wins when nothing else is within **Inner Range**, because there is always a grid crossing somewhere near.

In **Wireframe**, **Ghost** and **X-Ray** views, you can snap to mesh points, edges and centers through other meshes. Opaque views, including **Hidden Line**, hide snap targets behind surfaces.

| Type | Snaps to |
|---|---|
| **Grid** | The nearest grid crossing (see below). |
| **Vertex** | Any vertex. |
| **Edge** / **Edge Center** | Any point along an edge / the middle of an edge. |
| **Polygon** / **Polygon Center** | Any point on a polygon / the average of its vertices. |
| **Intersection** | Where an edge passes through a polygon. |
| **Box** | The corners of each item's box, and of one box around them all. |
| **Pivot** | An item's pivot. |
| **World Axis**, **Straight Line**, **Right Angle** | Pen: a new segment locks to a world axis, to the line of the one before, or at a right angle to it. They don't affect Move, Rotate or Scale. With **World Axis** ticked, the **Center** handle of [Mirror](../duplicate/mirror.md) also snaps to the work plane's axes. |

## How grid snapping works

- The point snaps to grid crossings **on the work plane**, along its two axes, also when you have laid the plane on a slanted part. Its height above or below the work plane is kept. So a handle that sits half a metre above the floor snaps to a spot straight above a crossing, and in a perspective view it can look as if it missed the grid lines. To put something onto the floor, snap a point that is on the floor (for example a bottom corner, with the **Action Center** set to put the handle there).
- With **Action Center: Element**, the handle is where you clicked, so that point is what lands on the grid, not the item's corner or center.
- Without **Use Fixed Grid**, the crossings are those of the grid the view shows at its current zoom: the step shown as **Grid** in the lower right of the view. The view grid's faint lines are that step; the brighter lines are every fifth.

## Grid Options

| Name | What it does | Default |
|---|---|---|
| **Use Fixed Grid** | Snap to crossings every **Grid Size**, counted from the world origin, instead of the grid the view shows. In a flat view turned onto a fixed work plane they count along the plane, from its center. | Off |
| **Grid Size** | The fixed grid's square size. | 0.2 m |
| **Show Grid** | Draw the fixed grid over the view in its own colour (Preferences > Display > Colors > Highlights > **Fixed Snap Grid**), so you can see where it snaps. Needs **Use Fixed Grid**; drawn while grid snapping is on. | Off |
| **Distance** | How close to a crossing the point must be before it snaps, as a share of a grid square. 100 % always snaps to the nearest crossing. | 100 % |

## Tips

- **Inner Range** is how close (in screen pixels) a target must be to snap; **Outer Range** is how close it must be to show the pre-highlight marker.
- A drag constrained to one arrow stops at the point on that arrow nearest the target. While you drag, the snap aim follows your pointer, not the arrow, so you can point at a target beside the arrow and the handle lines up with it. This works the same for Move's arrows, a primitive's side and arrow handles, falloff axis handles and other one-axis handles.

## Related

- [Action Centers](action-centers.md)
- [Edit menu](../menus/edit.md)
