<!-- help-ids: Vertex Extrude ; template: tool ; since: 0.1.0 -->
# Vertex Extrude

**Vertex Extrude** pulls the selected points out into spikes: each one is bevelled by **Width** and the new cap pushed out by **Extrude**.

![A corner of a 1 m cube extruded 0.3 m with Vertex Extrude](../images/vertex-extrude.png)

## How to use

1. Press **1** for Vertices and select the points.
2. Press **Shift+X**, or click **Vertex Extrude**.
3. Drag in the view, or type **Extrude** and **Width**. Dragging up
   changes **Extrude** and sideways changes **Width**; a slanted drag
   changes both. Each moves at about a quarter of the pointer's distance.
4. **Shift**-drag to keep this extrusion and start a new one from the new
   points, from zero.
5. Middle-click to extrude the new points again with the same **Extrude**
   and **Width**; a middle drag then shapes the new one.
6. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Extrude** | How far the new point moves out. | 0 m |
| **Width** | How wide the base of the spike is. At 0 nothing is extruded, so drag or type a Width first. | 0 m |
| **Use Material**, **Material Name** | Gives the new polygons a material of their own. Type a name, or click **▾** to pick one of the scene's materials. | Off |

With nothing selected, every point is extruded.

## Related

- [Vertex tab](index.md)
- [Selection modes](../selection/selection-modes.md)
- [Vertex Bevel](vertex-bevel.md)
