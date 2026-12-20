<!-- help-ids: Extend, edge.extend ; template: tool ; since: 0.1.0 -->
# Extend

**Extend** adds a new row of polygons at the selected border edges, and moves, turns or scales the new edges with its handles.

![The top front edge of a 1 m cube extended 0.3 m along Z](../images/edge-extend.png)

## How to use

1. Press **2** for Edges and select the edges.
2. Press **Z**, or click **Extend**.
3. Drag the move, rotate or scale handles, or type the offsets.
4. Middle-click to extend again from the new edges with the same offsets;
   a middle drag then shapes the new one.
5. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

With the **Element** Action Center, right-click a polygon, edge or point to pick the center and axes for Extend. You can do this before the first left-click that starts the extension, or while its handles are showing.

## Properties

Extend's rows are the offset (X, Y, Z), the rotation and scale of the new edges, **Segments**, **Shift** (moves the new edges outward, flat along the surface), **Inset** (moves them into the surface, against its facing), and which handles show. They can also be set from scripts with `tool.attr edge.extend`.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
- [Edge Extrude](edge-extrude.md)
