<!-- help-ids: Offset Cut ; template: tool ; since: 0.1.2 -->
# Offset Cut

**Offset Cut** cuts a strip of even, four-sided polygons along a seam. Use it
after a [Boolean](../edit/booleans.md) and before
[Edge Bevel](edge-bevel.md): the bevel then has clean polygons to work in
instead of the slivers and long triangles a Boolean leaves.

It helps most where a cut crosses a curved surface. On flat faces and
lettering, Edge Bevel usually does well without it.

## How to use

1. Cut or join two shapes with a Boolean.
2. Switch to Edges mode and click **Offset Cut** with nothing selected. It
   takes the Boolean's seam. To use another seam, select its edges first.
3. Drag right to widen the strip, or type a **Width**.
4. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it
   back.
5. The seam is still selected: click **Edge Bevel** and make the bevel no wider
   than about half the strip.

## Options

| Option | What it does |
|---|---|
| **Width** | How far the strip reaches from the seam on each side, measured along the surface. |
| **Sides** | **Both Sides** puts a strip on each side of the seam. **One Side** puts it only on the side that goes round the outside of the cut. |
| **Flip** | With **One Side**, puts the strip on the other side of the seam. |
| **Even Points** | Spaces the seam's points evenly where it curves. Corners stay where they are. It works with **Both Sides**. |
| **Rows** | How many rows of polygons run across the strip, 1 to 32, evenly spaced. With more than one, keep the bevel inside the row beside the seam. |

## What it does with the mesh

- Only the polygons near the seam change. Flat faces stay exactly flat.
- The strip never crosses a sharp or hard edge, a UV seam, or a border between
  materials or parts. It turns a corner on one that meets the seam, and stops
  short of one that runs beside it.
- UVs, weights, colors, morphs, materials and edge weights keep the values
  they had in each place.
- The seam needs a polygon on both sides. It may end at the border of an open
  mesh.
- Where there isn't room for the whole **Width**, such as between two holes or
  beside a sharp edge, the strip gets narrower there and stays full width
  everywhere else. The status line says how wide it is at its narrowest. Keep
  the bevel under half of that.
- Where even points would leave no room for the strip, the seam keeps its own
  points.

## When it says no

Offset Cut leaves the mesh as it was and says why when:

- the strip would have to be less than about a tenth of its **Width**
  somewhere. Use a smaller **Width**.
- the two shapes barely touch, so the seam has a needle-sharp point. Move the
  shapes so they overlap more or less, or select only part of the seam.

## In the Mesh Stack

Offset Cut can also be a step in the [Mesh Stack](../panels/mesh-stack-tool-steps.md),
above a **Boolean** step. The strip is then cut again whenever the shapes
change, so it follows when you move the cutter.

1. Add a **Boolean** step and pick its cutter.
2. Add **Offset Cut** and set its **Width**. Leave its **Selection** empty and
   it takes the Boolean's seam.
3. To round the seam too, add **Edge Bevel**, and in its **Selection** add
   **Select by Boolean Seam**.

If the strip has to be narrower somewhere, or there is no seam to follow, the
step's row says so.

## Related

- [Booleans](../edit/booleans.md)
- [Edge Bevel and Edge Chamfer](edge-bevel.md)
