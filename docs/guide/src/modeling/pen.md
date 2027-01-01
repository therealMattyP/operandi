<!-- help-ids: Polygon Pen, prim.pen ; template: tool ; since: 0.1.0 -->
# Pen

**Pen** makes a polygon, or a string of points or a line, from points you click one by one.

![A five-sided polygon made with five clicks on the ground, with its Tool Properties](../images/pen.png)

## How to use

1. Make sure the mesh you want to work on is selected in the **Items list**.
2. Click **Pen** in the **Draw** section of the **Main** tool tab.
3. Click in the **3D view** to place each point. The polygon follows the
   points in the order you click them.
4. **Shift**-click to start the next polygon.
5. Press **Q**, or click **Drop**, to keep it and close the tool.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | What a click does: **Add** points, **Edit** them, or **Delete** them. | Add |
| **Type** | What the points make: **Polygon**, **Vertices**, **Subdivision**, **Polyline**, **Catmull-Clark** or **B-Spline**. (**Spline Patch** is greyed: not available yet.) | Polygon |
| **Current Point** | Which point the Position fields edit. It's filled in the 3D view; the others are hollow. Click a point to make it current. | the last one |
| **Position X**, **Y**, **Z** | The current point's position. | where you clicked |
| **Flip Polygon** | Reverses the new polygons so they face the other way. | Off |
| **Close** | Joins the last point back to the first (for **Polyline** and walls). | Off |
| **Merge** | A click on an existing point of the mesh, or within about 25 pixels of it, reuses that point: the new polygon shares it instead of adding a copy. | Off |
| **Make Quads** | Click a starting edge, then each click adds a quad. **Control**-click ends the strip with a triangle; **Shift**-click starts a new strip. | Off |
| **Wall Mode** | Turns the clicked path into a wall strip: **Off**, **Both Sides**, **Inner** or **Outer**. Right-drag sets **Offset**. | Off |
| **Offset**, **Inset**, **Segments** | The wall's distance, inset and rows. Greyed until you choose a **Wall Mode**. | 0 m, 0 m, 10 |
| **Align**, **Orient**, **Local**, **Corner** | Kept with the tool for later; they don't change typed points or walls yet. | On, Off, Off, Off |
| **Select New** | Selects the new element when you drop the tool. | On |
| **Make UVs** | Gives the new geometry a UV map called Texture, laid out as **Project To** says. | Off |
| **Project To** | **Backdrop**: the Backdrop picture under the points in the view you draw in; with no picture, flat in X and Y. **Action Axis**: flat in X and Y, scaled so the drawn line's longer side is 1. **U/V Direction**: on a wall, U runs along the drawn line from 0 to 1 and V across the wall; other shapes are flat. Greyed until **Make UVs** is on. | Backdrop |

**Distance**, **Straight Line Snap**, **World Axis Snap** and **Right Angle Snap** are greyed: they only act on clicked points, which aren't measured yet.
**Show Angles**, **Show Handles** and **Show Numbers** are greyed: not available yet.

## Related

- [Interface](../interface/window.md): the **Toolbox** and **Tool Properties**
- [Topology Pen](topology-pen.md), [Curve](curve.md)
