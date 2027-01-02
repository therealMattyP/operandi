<!-- help-ids: Vertex Bevel ; template: tool ; since: 0.1.0 -->
# Vertex Bevel

**Vertex Bevel** cuts the selected points off: each corner becomes a small new polygon, its sides set back by **Inset** along the edges.

![A corner of a 1 m cube bevelled with Vertex Bevel, Inset 0.25 m](../images/vertex-bevel.png)

## How to use

1. Press **1** for Vertices and select the points.
2. Press **B**, or click **Vertex Bevel**.
3. Drag the blue scale handle, drag in the view, or type **Inset**. A right drag changes **Segments**.
4. **Shift**-drag to keep this bevel and start a new one on the new
   points, from zero.
5. Middle-click to bevel the new points again with the same **Inset**; a
   middle drag then shapes the new bevel.
6. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Inset** | How far along each edge the cut is made. An inset longer than an edge stops at its far end. | 0 m |
| **Use Material**, **Material Name** | Gives the new polygon a material of its own. Type a name, or click **▾** to pick one of the scene's materials. | Off |
| **Segments** | How many segments round each side of the cap; 1 is flat. Above 1 the count is even (2, 4, 6 ...): an odd number steps on to the next even one. | 1 |

With nothing selected, Vertex Bevel cuts off every point of the mesh, as
**Vertex Extrude** does. Border points keep their open side.

## Tips

- On a scaled item, the distances you type are in the mesh's own units: 0.2 on an item scaled by 2 looks like 0.4 in the scene. Dragging still follows the pointer.
- At a point where three polygons share an edge, every edge there gets its new point and one polygon closes them all. **Round Level** has to be 0 there.

## Related

- [Vertex tab](index.md)
- [Selection modes](../selection/selection-modes.md)
- [Bevel (polygons)](../modeling/polygon-bevel.md)
