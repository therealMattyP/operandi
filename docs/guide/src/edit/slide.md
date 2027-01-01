<!-- help-ids: Edit Slide ; template: tool ; since: 0.1.0 -->
# Slide

**Slide** moves points or edges along the edges next to them, so the shape stays the same while the polygons shift.

## How to use

1. Press **2** for Edges (Edge Slide) or **1** for Vertices (Vertex Slide),
   and select what to slide.
2. Click **Slide** in the **Edit Tools** section of the **Edit** tool tab.
3. Drag in the view to slide.
4. Press **Q** to drop the tool.

## Which way it slides

In **Radial** mode (the default), a positive amount slides edges toward
the side that lies nearer the mesh's own centre point (its origin), and a
negative amount slides them the other way. When the edges turn a corner,
the first edge of the run decides and the rest follows on the same side.
The corner point stays where it is on the inside of the turn, and goes
straight on along its edge on the outside. Only the shape decides this:
flipping polygons, moving the item, or selecting the edges in a different
order doesn't change it. A loop on the border of the mesh always slides
inward.

In **Linear** mode, **Direction** picks the side instead: each point
slides along whichever of its edges points most along Direction. Points
still follow their own edges, and Linear never merges points.

## Properties

| Property | What it does | Default |
|---|---|---|
| **Interpolation** | **Percent** slides a share of each edge; **Distance** slides a set length. Switching sets the amount back to 0. | Percent |
| **Percent** | Percent interpolation: how far along each edge (1 is all the way). Greyed with Distance interpolation. | 0 |
| **Distance** | Distance interpolation: how far, in metres. Greyed with Percent interpolation, where it does nothing. | 0 m |
| **Mode** | Edges only. **Radial** picks the side from the mesh's origin; **Linear** picks it from **Direction**. | Radial |
| **Direction** | Linear only. The direction that picks each point's side. Linear slides nothing while it is 0, 0, 0. | 0, 0, 0 |
| **Use Handle Vector** | Linear only. Kept with the tool's settings; it doesn't change the slide yet. | Off |
| **Stop Negative Slide** | Also known as Stop at Edges. On edges, the slide still goes either way but stops at the neighbouring edges: Percent goes at most 100% each way, and Distance goes at most the length of the shortest edge any slid point travels along (across the whole selection). Points that reach their neighbour merge there. On points, it keeps the slide between 0% and 100%, so negative amounts do nothing. | Off |
| **Loop Slide** | On points, keeps each point on its edge. On edges the slide comes out the same either way. | On |
| **Merge Vertices** | Edges: shown for reference. Radial always merges points that reach their neighbour; Linear never does. | On |
| **Duplicate** | Edges only. Leaves the selected edges where they are and slides a new copy, joined by a strip of new polygons, so you get a new loop. The copy joins the selection. At exactly 100% the copy merges into the next loop and nothing is added; past 100% isn't allowed. On the inside of a corner only the copy is joined across, not the extra rows. | Off |
| **Segments** | With Duplicate, adds this many extra rows of polygons, evenly spaced between the edges and the copy. | 0 |
| **Preserve Curvature** | Points follow the surface's curve instead of the straight edge. | Off |
| **Slip UVs** | Slid points take new UVs so the texture stays still. | Off |
| **Inset**, **Reverse Direction**, **Reverse Inset**, **Keep Aspect** | Edges only. These shape a profile for the duplicated strip, so they stay greyed until a profile preset is chosen (Slide has no profiles yet). | 0, On, Off, On |
| **Snapping** | Kept with the tool's settings. A typed amount is never snapped. | Off |
| **Face Handle** | Kept with the tool's settings; it doesn't change the slide. | On |
| **Handle Line Size** | Edges only. Kept with the tool's settings. | 2.5 |
| **Relax**, **Projection** | Edges only. They belong to sliding in a UV map, so they're greyed until **UV Map** names one. They're kept with the tool's settings but don't change the UVs yet. | 0%, Off |

Slide works in Vertex and Edge modes; in Polygon and Item mode it is greyed
(a polygon slide isn't available yet).

## Related

- [Edit tab](index.md)
