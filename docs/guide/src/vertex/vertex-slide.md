<!-- help-ids: Vertex Slide ; template: tool ; since: 0.1.0 -->
# Vertex Slide

**Vertex Slide** moves points along one of their edges, so the shape of the mesh stays the same.

## How to use

1. Press **1** for Vertices and select the points.
2. Press **S**, or click **Vertex Slide**.
3. A blue arrow shows along each edge of the first selected point. Press the arrow of the edge you want and drag. The point slides along that edge whichever way you drag, by how far the drag goes along the arrow. The arrows move with the point as it slides, and stay on it while you turn the view. Press an arrow again for another slide from where the point is now.
   The green arrow along the point's normal moves the points straight out from (or into) the surface instead, each along its own normal, by the distance you drag; **Interpolation** switches to Distance.
4. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Merge Vertices** | A point that reaches its neighbour merges with it. | Off |
| **Duplicate** | The points stay where they are and new points slide instead. Along an edge, each new point lands on the edge it slides along and becomes part of the polygons on that edge; no polygon is split. The original and new points are selected afterwards. | Off |
| **Segments** | With **Duplicate** on, this many extra points, evenly spaced between each point and its copy. | 0 |
| **Face Handle** | Kept as a setting; it doesn't change the slide yet. | Off |

With several points selected, only the first selected point shows arrows. Each point slides along its own edge that heads most the way of the pressed arrow, by the same share of its edge.

With **Interpolation** set to Distance, a distance longer than the edge carries the point past its neighbour, which can fold the polygon at the end. Turn on **Stop Negative Slide** to halt each point at its neighbour instead; with **Merge Vertices** on it then merges there.

With **Duplicate** on, a slide to 100% puts the new point on the neighbouring point: with **Merge Vertices** on the two are one, so nothing is added, and with it off both stay. Duplicate can't slide past the neighbour.

With **Duplicate** on, the green arrow lifts the new points straight off the surface and leaves the originals in place. The new points aren't part of any polygon.

## Related

- [Vertex tab](index.md)
- [Selection modes](../selection/selection-modes.md)
- [Slide](../edit/slide.md)
