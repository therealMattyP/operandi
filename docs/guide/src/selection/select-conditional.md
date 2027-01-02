<!-- help-ids: Grow with Pattern..., operandi.select.growPattern, Edges by Length..., Edges by Normal..., Edges by Direction..., Polygons by Area..., Random Selection..., Select Non-Adjacent Polygons..., Select Non-Adjacent Vertices..., Edges by Polygon Angle..., Colinear by Angle..., operandi.select.edgeLength, operandi.select.edgeNormal, operandi.select.edgeDirection, operandi.select.polygonArea, operandi.select.random, operandi.select.nonAdjacent, operandi.select.nonAdjacentVertices, operandi.select.edgePolygonAngle, operandi.select.vertexColinearAngle ; template: concept ; since: 0.1.0 -->
# Conditional selection

These commands select the elements that meet a measured condition: a length, a direction, an area, a chance, or an angle. They are in the Select > Conditional menu. Each opens a dialog with its settings first.

## Commands

| Button | Selects | Settings (defaults) |
|---|---|---|
| **Edges by Length...** | Edges shorter than, between or longer than a length. | **Operator** Range, **Length** 0.1 m, **Minimum** 0 m, **Maximum** 1 m |
| **Edges by Normal...** | Edges that face like the last selected edge. | **Tolerance** 0°; **Open Edges** Outward (a border edge faces out of its polygon) or Polygon Normal |
| **Edges by Direction...** | Edges that run like the last selected edge, either way along it. | **Tolerance** 0° |
| **Edges by Polygon Angle...** | Edges whose two polygons meet at an angle in range. | **Convex** on, **Concave** off; **Operator** Greater Than, **Angle** 30° |
| **Polygons by Area...** | Polygons smaller than, between or larger than an area. | **Operator** Range, **Area** 0.01, **Minimum** 0, **Maximum** 1 |
| **Colinear by Angle...** | Points where their two edges bend by at most **Angle**; curve points count too. | **Angle** 1° |
| **Random Selection...** | About **Percentage** of the current mode's elements, drawn from **Seed**. | **Seed** 0, **Percentage** 50% |

The dialogs in the table also have **Deselect**, which takes the matching elements out of the selection instead of adding them. Edges by Normal and Edges by Direction compare with the last edge you selected, so select one edge first.

Lengths, areas and directions are measured in world space, so a scaled mesh is measured as you see it.

## Select Non-Adjacent Polygons

In **Select > Conditional**, choose **Non-Adjacent Polygons...** to replace the active mesh's polygon selection. Turn on **Deselect** to remove the matching polygons from the current selection instead. **Number** requests a count. When it is 0, **Percentage** requests a share of the mesh's polygons instead. Percentage starts at 10% and is unavailable while Number is nonzero.

By default, selected polygons share no points or edges. Turn on **Allow Shared Vertex** to let them touch at points while still excluding shared edges. **Seed** controls the random order and makes the result repeatable on the same mesh. With the same mesh and seed, increasing Number or Percentage keeps the earlier picks and adds more in the same order. The selection may stop short of the requested size when no more polygons fit.

## Select Non-Adjacent Vertices

In **Select > Conditional**, choose **Non-Adjacent Vertices...** to replace the active mesh's vertex selection. **Seed** controls the repeatable order. **Number** 0 uses **Percentage**, which defaults to 10%. **Deselect** removes the matching vertices from the current selection.

Selected vertices never share an edge. Increasing the count or percentage keeps earlier picks when the mesh and seed stay the same. Selection stops when no more vertices fit.

## Related

- [Select by shape](select-by-shape.md)
- [Select tab](select-tab.md)

## Grow with Pattern

Select one or more vertices, edges or polygons, then choose **Select > Conditional > Grow with Pattern...**. The command replaces the selection. **Steps** limits growth from the nearest starting element. Vertices follow edges, edges meet at endpoints and polygons meet at shared vertices.

The starting selection is ring 0. **Pattern** repeats from there. Use `1` or `T` to keep a ring and `0` or `F` to skip it. The defaults of 2 steps, offset 0 and pattern `10` keep the starting selection and ring 2. Set **Offset** to 1 to keep only ring 1. Negative offsets wrap backwards.

To keep rings 0, 2 and 4 from the command line, run `operandi.select.growPattern steps:4 offset:0 pattern:10`.
