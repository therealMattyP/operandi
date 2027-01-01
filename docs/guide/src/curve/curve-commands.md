<!-- help-ids: curves.setColor, curve.winding, poly.makeCurveOpen, poly.makeCurveClosed, poly.makeCurveFill ; template: concept ; since: 0.1.0 -->
# Curve commands

One-click commands for building curves and polygons from them.

| Button | What it does |
|---|---|
| **Set Curves Color…** | The colour curves draw in this view. A view setting, not saved in the scene. |
| **Freeze...** | Freezes curves and subdivision surfaces into plain polygons, with the last [Freeze](../edit/freeze.md) settings. |
| **Align Winding** | Makes every selected closed curve run the same way round. |
| **Make Open Curve** | Makes an open curve through the selected points, in the order you selected them. |
| **Make Closed Curves** | Makes a closed curve through the selected points, in the order you selected them. |
| **Make Curve Fill** | Adds a flat polygon filling each selected closed curve; the curve stays. |
| **Edges to Curves** | Makes Polyline, Spline, Bezier or B-Spline curves along the selected edges; see [Edges To Curves](../edge/edge-commands.md#edges-to-curves). |

## Curve colour

Curves that aren't selected draw in the **Curves** colour under
**Preferences > Display > Colors > Geometry**. It starts as the teal that
curves have in the tool icons, and **Reset** puts that back. A **Wireframe
Color** set for the item or the view applies to its curves too, until you
pick a **Curves** colour of your own.

Selected and highlighted curves still show the selection and highlight
colours, and **Set Curves Color…** wins over the **Curves** colour while
its override is on.

## Related

- [Curve tab](index.md)
- [Curve offsets and conversions](offset-convert.md)
