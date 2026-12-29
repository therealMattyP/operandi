<!-- help-ids: Curve Extrude, Bezier Extrude, B-Spline Extrude, Pen Extrude, Curve Clone, Curve Instance, Curve Instancer, Curve Transform, Bezier Clone, Bezier Instance, Bezier Instancer, Bezier Transform, B-Spline Clone, B-Spline Instance, B-Spline Instancer, B-Spline Transform, Pen Clone, Pen Instance, Pen Instancer, Transform Pen ; template: tool ; since: 0.1.0 -->
# Path tools

The path tools work along a path you click out in the view: a smooth **Curve**, a **Bezier** path with handles, a **B-Spline**, or a straight-line **Pen** path. **Extrude** stretches the selected polygons along the path; **Clone** puts copies along it.

![Copies of a 1 m cube along a curve clicked out with Curve Clone](../images/path-clone.png)

## How to use

1. Select the polygons to extrude or copy.
2. Click the tool on the **Duplicate** tool tab: **Curve Extrude** (Control-click:
   **Bezier Extrude**) or **Curve Clone**, or one of the other path buttons.
3. Click in the view to place the path's points, as with the
   [Curve](../modeling/curve.md), [Bezier](../modeling/bezier.md),
   [B-Spline](../modeling/b-spline.md) and [Pen](../modeling/pen.md) tools.
4. Press **Q**, or click **Drop Tool**, to keep the result.

## Follow a curve you already have

Already drew the curve? Use it as the path instead of clicking a new one.

1. Select the polygons to extrude. For a curve in the same mesh, click the curve first. If its Draw tool opens, drop that tool, then Shift-click the polygons. A curve on another visible mesh can stay unselected.
2. Click **Curve Extrude** (or Curve Clone, or a Bezier or B-Spline version), then click once in empty space in the view. That click takes the curve as the path; it doesn't add a point. While the pointer is over the view, the curve that click will take is lit up. With several background curves it is the one made first, wherever it is in the Items list; use **Follow Curve** for another.
3. Press **Q**, or click **Drop Tool**, to keep the result.

You can also pick any curve in the scene from **Follow Curve** in the path section of the tool's properties. The list shows usable curves on visible meshes by item name, including curves produced by a Mesh Stack on another mesh.

Either way the curve's points are copied into the path, so the tool switches to the curve's own kind (a straight-line curve becomes a Pen path). The original curve is left alone. You can still drag the copied points in the view; the path is then your own, and **Follow Curve** goes back to **None (draw in the view)**.

Where the result goes depends on **Start at Source**. On (the default for Curve, Bezier and B-Spline Extrude), the curve's shape starts at your polygons, wherever the curve itself sits. Off, the sweep runs along the curve where it is.

A whole closed curve makes a ring. If the source polygons share edges with the rest of the mesh, the ring has its own seam and the source polygons stay in place.

**Align to Normal** (under Path Steps, off by default) first turns the polygons so they face along the start of the path. Along a curve that twists through space, each step turns the polygons only as much as the curve bends there, so nothing spins about the curve on its own.

To keep the result tied to the curve, so that it follows when you reshape the curve later, use the **Curve Extrude** step in the Mesh Stack instead, with the curve's mesh as its **Path Item** (see [Tool steps in the Mesh Stack](../panels/mesh-stack-tool-steps.md)).

## Roll and pull at each point

Click a path point in the view to make it the **Current Point**, then set its values in the path section of the tool's properties.

- **Bank Angle** rolls the path at that point, in the Extrude and Clone tools. Between two points the roll changes evenly. **Twist** adds an even turn from the start of the path to its end.
- **Weight** (B-Spline paths) sets how hard the point pulls the path toward itself: 0% is the usual pull, 100% is twice that, and -100% lets go of the path.

An open B-Spline path never reaches the angles of its last two points, so **Bank Angle** is greyed there. It is also greyed on Bezier paths for now; **Bank** rolls the whole Bezier path instead.

## Extrude a curve

Curve Extrude can sweep a curve as well as polygons.

1. In **Polygon** mode, select one or more curves and no polygons. (With polygons selected too, the curve is the path.)
2. Click **Curve Extrude** and place the path.
3. Turn on **Curve Cage** to extrude the straight lines between the points of a B-Spline or Bezier curve. Off, the smooth curve is extruded.

The curve is used up. **Cap Start** and **Cap End** close the ends with a polygon across the curve's shape, and **Invert** turns the walls and caps round together. A straight curve gets no caps.

## The tools

| Path | Extrude | Clone | Instance | Instancer | Transform |
|---|---|---|---|---|---|
| Curve | Curve Extrude | Curve Clone | Curve Instance | Curve Instancer | Curve Transform |
| Bezier | Bezier Extrude | Bezier Clone | Bezier Instance | Bezier Instancer | Bezier Transform |
| B-Spline | B-Spline Extrude | B-Spline Clone | B-Spline Instance | B-Spline Instancer | B-Spline Transform |
| Pen | Pen Extrude (one section per point) | Pen Clone (one copy per point, turned to follow the path) | Pen Instance | Pen Instancer | Transform Pen |

Hold **Alt** (**Option** on a Mac) and **Curve Clone** turns into **Curve Instance**; click it while it shows.

## Related

- [Duplicate tab](index.md): copies, instances, Instancers and Transform versions
- [Clone](clone.md)
