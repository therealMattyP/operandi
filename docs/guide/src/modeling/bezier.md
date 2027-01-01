<!-- help-ids: Bezier Curve, prim.bezier ; template: tool ; since: 0.1.0 -->
# Bezier

**Bezier** draws a curve whose shape at each point you set with two handles, **In** and **Out**.

![A Bezier curve through four points clicked on the ground, with its Tool Properties](../images/bezier.png)

## How to use

1. Make sure the mesh you want to work on is selected in the **Items list**.
2. Hold down **Curve** in the **Draw** section of the **Main** tool tab, then pick
   **Bezier**.
3. In the **3D view**:
   
   - Click to add a sharp point after the current one. Click and drag to add a point with handles.
   - Drag a point to move it; **Control**+drag keeps it on one axis.
   - Right-click the first point to close the curve.
   - Middle-click a point to delete it.
   - **Shift**-click to start a new curve.
4. Drag a round handle to change how the curve bends through its square point. When grips land on top of each other, the tool draws them slightly apart so you can still grab each one.
5. Press **Q**, or click **Drop**, to keep it and close the tool.

**Mode** has an extra choice here, **Insert**, which adds a point on the
curve between two others.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | What a click does: **Add**, **Insert**, **Edit** or **Delete** points. | Add |
| **Number of Points** | How many points the curve has. Type a number to add points at the origin (or remove them from the end), then place each one with **Current Point** and **Position**. | the points you clicked |
| **Current Point** | Which point the fields edit. | the last one |
| **Position** | The current point's place (X, Y, Z). | where you clicked |
| **In**, **Out** | Where the current point's two handles are. | on the point |
| **Closed** | Joins the last point back to the first. | Off |
| **Filled** | Adds a polygon that fills a closed curve, following its drawn shape (not its handles). Greyed while the curve is open. | Off |
| **Make UVs** | Gives the curve a UV map called Texture that runs from 0 to 1 along it; a filled curve's polygon gets a flat X and Y layout. | On |
| **Tangent Handle** | What dragging one handle does to the other: **Keep Tangent** keeps them in line, **Uniform Length** also keeps them the same length, **Break** moves one alone. | Keep Tangent |

## Tips

- On an open curve, the first point has an outgoing handle and the last has an incoming handle. Adding another point continues the previous endpoint's tangent into the new span.
- In Polygons mode, clicking a curve of this kind turns this tool on in **Edit** mode with its points ready to drag. Click past the points to go back to selecting. **Preferences > Selection: Selecting a Curve Opens Its Tool** turns this off.
- In Edges mode, hover or click the curve itself to pick the stretch between two points. Handles aren't edges, so they don't pick there; select them in Vertices mode.

## Related

- [Interface](../interface/window.md): the **Toolbox** and **Tool Properties**
- [Curve](curve.md), [B-Spline](b-spline.md)
