<!-- help-ids: Radial Align, Linear Align ; template: tool ; since: 0.1.0 -->
# Radial Align and Linear Align

**Radial Align** puts the selected loop, points or polygon border on a circle, an arc or a regular polygon. **Linear Align** lines up each selected run between its two end points.

![A selected patch of a sphere made round with Radial Align](../images/radial-align.png)

## Radial Align

1. Select a loop of edges or points, or polygons (their border is used).
2. Click **Radial** in the **Align Tools** section of the **Deform** tool tab.
3. Drag left or right in the view to change **Radius**, up or down to
   turn the shape (**Start Angle**). Middle-drag changes **Weight**, and
   right-drag the **Smoothing Iterations**. Or set the shape in **Tool
   Properties**.
   Your first click or drag also shows the tool's handles: a center point
   with a small move gizmo, in the middle of the selection's border, and a
   point on the circle's edge. It doesn't matter where you click. Drag the
   edge point to change **Radius**; drag the center point or the
   gizmo's arrows to move the circle. Your first click also starts
   **Radius** at the selection's own size, even if you typed one before.
4. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

The **Radial Align** step in the Mesh Stack uses polygon selections. If
you feed it an edge or point selection set, it reports an error. To align
an edge or point loop directly, use the tool in the **Deform** tab.

### Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | **Circle**, **Arc** or **N-Sided** (a regular polygon). | Circle |
| **Sides**, **Rotate** | **N-Sided**: how many sides, and how far it is turned. | 5, 0° |
| **Radius** | The circle's radius; 0 fits it to the selection. With several separate patches it is the size of the one with the lowest polygon number, and the others grow or shrink by the same amount (**Circle** only). | 0 m |
| **Start Angle**, **Central Angle** | Where the shape starts, and how far an **Arc** goes round. | 0°, 360° |
| **Weight** | How far points move toward the shape: 100% all the way. | 100% |
| **Smoothing Iterations** | How many smoothing passes run on the points inside a polygon selection. With **Flatten** and **Keep Curve** off, low values keep more of the bulge and 0 leaves the inside points in place. | 50 |
| **Flatten** | Projects the inside points onto the border's plane before smoothing. The border follows the chosen shape either way. | On |
| **Keep Curve** | Lays the shape on the curved surface the selection is part of, so a circle on a cylinder or ball doesn't leave a flat spot. | Off |
| **Exponent** | Bends the spacing of the points along the shape. | 0 |

**Center** (X, Y and Z) is the middle of the circle, filled in by your first click in the view. With several separate groups of polygons it belongs to the one with the lowest polygon number, and only that one moves. In **Arc** and **N-Sided** it only moves the handle. **Radial Handle** is kept with the tool but shows in grey: it doesn't change the result yet.

### Keep the curve

Turn on **Keep Curve** to round a patch without flattening it, for example
where a pipe will join a cylinder. The shape is exactly round when you look at
it straight on, as if it had been drilled. The points inside a polygon
selection are spaced out evenly and stay on the surface too, so **Flatten**
has nothing to do and shows in grey.

- The surface is the mesh as it was when the tool started, rounded between its points.
  Polygons that meet at more than 50° count as a corner and stay sharp.
- If the shape is too big for the side it is on, its points stop at the sharp
  edge or the outline. Past the open border of a mesh the surface goes on
  straight.
- A loop that goes round a tube slides along the tube and can't change its
  thickness. Leave **Keep Curve** off to make such a loop round.
- A curve on its own has no surface to follow, so it becomes round as usual.
- In a UV view it is grey: a UV map is flat already.
- With subdivision on, it follows the control mesh, not the smoothed surface.

## Linear Align

1. Select an open run of edges or points (a closed loop has no ends to line
   up between).
2. Click **Linear** in the **Align Tools** section.
3. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

### Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | **Line** (straight between the run's ends) or **Curve** (a smooth curve through the run). | Line |
| **Uniform** | Spaces the points evenly; off, each moves to its nearest spot on the line. | On |
| **Weight** | How far points move toward the line. | 100% |
| **Flatten** | Flattens the run. | On |
| **Align Length**, **Edge Length** | Resizes every run to **Edge Length** (0: the last run's length). | Off, 0 m |

## Related

- [Deform tab](index.md): what the Deform tools have in common
- [Quick Align](../modeling/quick-align.md)
- [Ground Align](../modeling/ground-align.md)
