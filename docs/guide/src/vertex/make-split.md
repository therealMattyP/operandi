<!-- help-ids: Make, poly.make, Vertex Split, vert.split, Vertex Split Edge, vert.splitEdge, Split, poly.split ; template: tool ; since: 0.1.0 -->
# Make Polygon and Split

Commands that build polygons from points, or cut points and polygons apart.

![Two opposite corners of a cube face joined by a new edge with Split Polygon](../images/split-polygon.png)

## The commands

| Button | Key | What it does |
|---|---|---|
| **Make Polygon** | **P** | Makes a polygon from the selected points, or from a chain of connected edges. Two border edges make a quad. |
| **Make Polygon...** | **Alt**-click Make Polygon | Asks what to make first: a face, a subdivision polygon or a curve. |
| **Split** |  | Gives each polygon at the selected points its own copy of the point, so the polygons come apart there. |
| **Split Edge** |  | Splits the selected points along edges. |
| **Split Polygon** | **Control+L** | Connects consecutive selected points with a cut. |

## Cutting through neighboring polygons

In Vertex mode, select two points across a connected surface and run **Split Polygon**. Where the cut crosses a shared edge, it adds a point on that edge and joins the cuts on both sides. On curved surfaces such as a sphere, the cut follows the polygons along a projected line between the selected points. A cut needs a clear, continuous path across the surface.

## Choosing what to make

**P** always uses the type **Auto**: a face, or the same type as the polygons it joins. To pick the type yourself, select points in Vertex mode, in the order the polygon should follow, then hold **Alt** (**Option** on a Mac) and click **Make Polygon**, or choose Geometry > Polygon > **Make Polygon...**.

| Type | Makes |
|---|---|
| **Auto** | What **P** makes |
| **Face** | A plain polygon |
| **Subdivs**, **Catmull-Clark** | A polygon that shows smooth, with that kind of subdivision |
| **Curve** | A smooth curve through the points |
| **Bezier** | A curve whose points go: curve point, two handles, curve point, and so on |
| **Polyline** | Straight lines from point to point |

**Close Curve** joins the last point of a **Curve** or **Polyline** back to the first. It is greyed out for the other types.

A Bezier needs 4, 7, 10 or more points in steps of three. With a number in between, it uses the last points you selected and leaves the first ones out. One point always makes a single-point polygon. Two points make a line, except that a **Curve** with **Close Curve** on stays a curve.

The new polygon is selected and the points are deselected. The type only applies to points: selected edges always make what Auto makes.

## Making a polygon from edges

In Edges mode, select three or more edges that join end to end and press **P**. Make Polygon builds one polygon through their points in order:

- an open chain closes from its last point back to its first, so three edges make a four-sided polygon, four edges a five-sided one;
- a closed loop of edges is filled.

The edges can be picked in any order. Where the chain borders existing polygons, the new one faces the same way as them. Select several separate chains to make one polygon from each in a single step; Undo removes them all. Two edges make a quad as before. One edge alone makes nothing, and neither do edges that branch or a short group beside a chain.

## Related

- [Vertex tab](index.md)
- [Selection modes](../selection/selection-modes.md)
