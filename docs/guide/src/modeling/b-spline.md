<!-- help-ids: B-Spline, prim.bspline ; template: tool ; since: 0.1.0 -->
# B-Spline

**B-Spline** draws a smooth curve pulled toward the points you click; the curve passes near the points rather than through them.

![A B-spline curve shaped by four points clicked on the ground, with its Tool Properties](../images/b-spline.png)

## How to use

1. Make sure the mesh you want to work on is selected in the **Items list**.
2. Hold down **Curve** in the **Draw** section of the **Main** tool tab, then pick
   **B-Spline**.
3. In the **3D view**:
   
   - Click to add a point after the current one.
   - Drag a point to move it; **Control**+drag keeps it on one axis.
   - Right-click the first point to close the curve.
   - Middle-click a point to delete it.
   - **Shift**-click to start a new curve.
4. Press **Q**, or click **Drop**, to keep it and close the tool.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | What a click does: **Add** points, **Edit** them, or **Delete** them. | Add |
| **Number of Points** | How many points the curve has. Type a number to add points at the origin (or remove them from the end), then place each one with **Current Point** and **Position**. | the points you clicked |
| **Current Point** | Which point the **Position** fields edit. | the last one |
| **Position** | The current point's place (X, Y, Z). | where you clicked |
| **Closed** | Joins the last point back to the first. | Off |
| **Filled** | Adds a polygon that fills a closed curve, following its drawn shape (not its handles). Greyed while the curve is open. | Off |
| **Make UVs** | Gives the curve a UV map called Texture that runs from 0 to 1 along it; a filled curve's polygon gets a flat X and Y layout. | Off |

**Start Control**, **End Control** and **Weight** are greyed: not measured yet.

## Tips

- In Polygons mode, clicking a curve of this kind turns this tool on in **Edit** mode with its points ready to drag. Click past the points to go back to selecting. **Preferences > Selection: Selecting a Curve Opens Its Tool** turns this off.
- In Edges mode, each edge is a piece of the curve itself: with five points the curve splits into four equal pieces, one per edge. Hover or click the curve where you see it.

## Related

- [Interface](../interface/window.md): the **Toolbox** and **Tool Properties**
- [Curve](curve.md), [Bezier](bezier.md)
