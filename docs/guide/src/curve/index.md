<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Curve tab

The **Curve** tool tab gathers the tools that draw curves, and the
commands that build, convert and offset them.

| Section | Buttons |
|---|---|
| **Tools** | [Bezier](../modeling/bezier.md), [Curve](../modeling/curve.md), [B-Spline](../modeling/b-spline.md), [Spiral](../modeling/spiral.md), [Sketch](../modeling/sketch.md), [Retopo Sketch](../edit/retopology.md), [Solid Sketch](../modeling/solid-sketch.md), [Tube](../modeling/tube.md), [Patch](../modeling/patch.md) |
| **Commands** | [Set Curves Color, Freeze, Align Winding, Make Curve, Make Curve Fill, Edges to Curves](curve-commands.md), [Curve offsets, conversions and Bezier Tangent](offset-convert.md) |

**Hair Guide** is greyed: hair isn't available yet.

## Select and delete curve points

Curves answer to the selection modes like other geometry:

- In **Vertices** mode, select points and press **Delete**: they leave
  their curve and the curve closes up around them. A **Bezier** point goes
  with its two handles, and a selected handle takes its point too. A curve
  left with too few points to draw is deleted.
- In **Edges** mode, double-click a span to select the whole curve.
- In **Polygons** mode, select a curve and press **Delete** to delete it.

## Related

- [Freeze](../edit/freeze.md)
