<!-- help-ids: Draw Patch, patch.draw ; template: tool ; since: 0.1.0 -->
# Patch

**Patch** fills the space between three or four curves that meet end to end with a grid of polygons.

![Draw Patch started, with its Tool Properties waiting for curves](../images/patch.png)

## How to use

1. Make sure the mesh you want to work on is selected in the **Items list**.
2. Hold down **Pen** in the **Draw** section of the **Main** tool tab, then pick
   **Patch**.
3. Click once in the **3D view**. A small square appears at the middle of
   each curve.
4. Click three or four squares round an outline, in order. The patch appears
   on the last one.
5. Press **Q**, or click **Drop**, to keep it and close the tool.

Draw the curves first, with [Curve](curve.md), [Bezier](bezier.md) or
[B-Spline](b-spline.md).

## Properties

| Name | What it does | Default |
|---|---|---|
| **Freeze** | On: the patch becomes ordinary polygons. Off: one live patch polygon that follows its curves. | Off |
| **Perpendicular**, **Parallel** | How many rows of polygons across the patch and along the first picked curve. With three curves, **Parallel** runs along the first two and **Perpendicular** along the third. Greyed until **Freeze** is on. | 10, 10 |
| **Type 1**, **Type 2** | How the rows are spaced: **Length** (evenly along the curve) or **Knot** (evenly between the curve's points). | Length |
| **Flip** | Turns the patch to face the other way. | Off |
| **Make UVs** | Gives a frozen patch a grid of UVs. | Off |

## Tips

- Where a curve shares a point with another one along its length, each part
  has its own square, so a network of curves gives you one patch for each
  opening. The curves themselves aren't cut.
- Curves that only touch or cross along the way don't count: they have to
  share a point. [Join](../vertex/merge-join.md) the two points first.
- If you pick a curve that doesn't go on from the last one, the picks start
  again from it. **Undo** clears the picks.
- With three curves, the triangles meet between the first two you pick.
- A live patch (**Freeze** off) keeps following its curves after you drop
  the tool. It is drawn as a grid too, but it is one polygon.
- If you delete one of its curves, that side becomes a straight line.

## Related

- [Interface](../interface/window.md): the **Toolbox** and **Tool Properties**
- [Curve](curve.md)
