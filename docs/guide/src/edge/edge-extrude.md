<!-- help-ids: Edge Extrude ; template: tool ; since: 0.1.0 -->
# Edge Extrude

**Edge Extrude** pulls the selected edges out into new polygons, like folding out a flap.

![The top front edge of a 1 m cube extruded 0.3 m with Edge Extrude](../images/edge-extrude.png)

## How to use

1. Press **2** for Edges and select the edges.
2. Press **Shift+X**, or click **Edge Extrude**.
3. Drag in the view, or type **Extrude** and **Width**. Dragging up
   changes **Extrude** and sideways changes **Width**; a slanted drag
   changes both. Each moves at about a quarter of the pointer's distance.
4. **Shift**-drag to keep this extrusion and start a new one from the new
   edges, from zero.
5. Middle-click to extrude again from the new edges with the same
   **Extrude** and **Width**; a middle drag then shapes the new one.
6. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Extrude** | How far the new edge moves out. | 0 m |
| **Width** | How far the new polygons spread sideways. At 0 nothing is extruded, so drag or type a Width first. | 0 m |

## Tips

- Edge Extrude also works at an edge three polygons share. The new edge joins two of them and the third one is cut back beside it. Where the polygons on the edge itself face opposite ways, use **Flip** or **Align** first.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
- [Extend](extend.md)
