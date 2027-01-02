<!-- help-ids: Render Curves, render.curves ; template: concept ; since: 0.1.2 -->
# Curves in renders

Turn on **Render Curves** and the curves and lines in a mesh render as tubes: springs, cables, handrails, line drawings. Nothing is added to your mesh, and the 3D view goes on drawing plain lines.

## Render a curve

1. Select the mesh item that holds the curve.
2. In **Properties**, open the **Mesh** tab and its **Render** section.
3. Turn on **Render Curves**, then set the **Curve Radius**.
4. Render, or turn on the render preview.

The switch covers every curve in the item: **Curve**, **Bezier**, **B-Spline** and lines, also ones that a Mesh Stack operation makes. The edges of ordinary polygons don't get tubes.

A tube takes its curve's material, and casts and receives shadows like any other surface. A [Section Cut](section-cuts.md) cuts it and fills the cut.

## Keep lines the same width

Set **Curve Units** to **Pixels** and a curve is as thick near the camera as far away, which suits diagrams and drawings. A radius of 1 makes a line 2 pixels wide, whatever the size of the picture. For a print at twice the size, double the radius to keep the same look.

## Draw a curve over time

Key **Curve End** from 0 % to 100 % and the curve draws itself. Both **Curve Start** and **Curve End** go by length, so it grows at an even speed however its points are spaced.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Render Curves** | Renders this item's curves and lines as tubes. | Off |
| **Curve Units** | **Meters** is real size. **Pixels** is a fixed width in the picture. | Meters |
| **Curve Radius** | Half the tube's thickness, before the item's scale: an item scaled to 200 % has tubes twice as thick, in both units. Each unit keeps its own number. | 0.05 m, 1 px |
| **Polygon Tubes** | Flat sides, pointed corners and ends cut off flat at the curve's ends. Off, tubes are round, with round corners and round ends that reach one radius past the curve's ends. | Off |
| **Curve Sides** | How many flat sides go round a tube with **Polygon Tubes** on. 2 makes a flat strip. | 8 |
| **Curve Start** | Where along its length each curve starts to render. | 0 % |
| **Curve End** | Where it stops. With **Curve Start** past **Curve End**, nothing renders. | 100 % |

## Good to know

- Textures placed by UVs need no UV map here: they run once round the tube (U) and along the part of the curve that renders (V), from 0 at **Curve Start** to 1 at **Curve End**.
- **Polygon Tubes** always look smooth round their sides, whatever the material's smoothing. The flat ends keep a sharp edge.
- An instance renders its curves as its source mesh does, so its rows are grey. Its own scale still counts.
- Hair from [Grow Strands](../curve/grow-strands.md) renders as hair without this switch. Turn it on and the strands become tubes of one thickness with the material's usual surface.
- To get real polygons that you can edit, use [Strand Tubes](../curve/strand-tubes.md) instead.
- A renderer kit that reads the scene file itself, instead of taking the finished surfaces from Operandi, doesn't show these tubes.

## Related

- [Curve](../modeling/curve.md)
- [Section cuts](section-cuts.md)
- [Rendering](basics.md)
