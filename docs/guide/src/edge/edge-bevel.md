<!-- help-ids: Edge Bevel, edge.bevel, Edge Chamfer, edge.chamfer ; template: tool ; since: 0.1.0 -->
# Edge Bevel and Edge Chamfer

**Edge Bevel** rounds the selected edges off with new rows of polygons; **Edge Chamfer** cuts them flat.

![The top front edge of a 1 m cube rounded with Edge Bevel: Inset 0.15 m, Segments 6](../images/edge-bevel.png)

## How to use

1. Press **2** for Edges and select the edges.
2. Press **B** (Edge Bevel), or click **Edge Bevel** or **Edge Chamfer**. The handles show at once on the selection.
3. Drag the arrow, drag in the view, or type the **Inset**.
4. Middle-click to bevel again, with the same values, on the edges the
   bevel selected (its whole strip, ends included). A middle drag changes
   **Depth** of the bevel you just made instead. When the same bevel can't be made on
   those edges, the status line says why and nothing changes. Edge Chamfer
   selects nothing after a chamfer, so its middle-click chamfers every edge
   of the mesh. Open edges that only grew a strip (**Boundary Extend**) stay
   selected.
5. Press **Q**, or click **Drop Tool**, to keep the result. **Cancel** takes it back.

![The same edge cut flat with Edge Chamfer, 0.15 m](../images/edge-chamfer.png)

## Handles

- **Offset** (Edge Chamfer): one arrow pointing out of the shape. Pull it away from the shape for a wider chamfer, push it back for a narrower one.
- **Inset** (Edge Bevel): the arrow along the selection's average normal. Drag it to widen the bevel.
- **Mitering Offset** (Edge Bevel): the second arrow, across the strip. Drag it to add an edge around the bevel: along each side and across each end.
- A left drag away from the handles changes **Inset** sideways and (Edge Bevel) **Mitering Offset** up or down, at about a quarter of the pointer's distance; a slanted drag changes both. **Control**+drag is ten times finer.
- A right-drag anywhere in the view changes **Segments** by one every 20 pixels, sideways only: right for more, left for fewer. A middle drag changes **Depth** of the current bevel, 32 % per 100 pixels. With **Edge Shape** Round it does so at any **Segments**, even 1, where **Depth** stays greyed and takes effect once **Segments** goes up.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | **Inset** measures along the sides; **Width** measures across the corner, so the sides move further on sharp corners. | Inset |
| **Inset** (or **Width**) | How far the bevel reaches from the edge. | 0 m |
| **Mitering Offset** | Edge Bevel: adds an edge this far beyond the bevel, one ring around it (along both sides and across the end polygons), to hold its shape when smoothed. 0 adds none. | 0 m |
| **Mitering** | Edge Chamfer: adds an edge this far beyond the chamfer, measured along the polygons beside it, to hold its shape when smoothed. Where two chamfered edges meet, the added edges meet at one point; at a corner of exactly three edges, all chamfered, they cross and run on through the chamfer. Added edges that don't fit are left out. 0 adds none. | 0 m |
| **Segments** | How many rows of polygons run across the bevel; 1 is a flat strip. Edge Bevel and Edge Chamfer count the same way. Greyed on Edge Chamfer with a **Profile**, which sets its own rows. | 1 |
| **Edge Shape** | **Round**, or **Square** and **Sharp** (two flat strips meeting at the original edge). On Edge Bevel, greyed while a **Profile** is picked. | Round |
| **Profile** | Shapes the strip with one of the [profiles](../modeling/profiles.md). Edge Bevel: replaces **Edge Shape**, and with **Segments** 1 the strip follows the profile's own points. When every selected edge lies on a flat wall, the profile stands out of the wall. Edge Chamfer: needs **Edge Shape** Round, always follows the profile's own points, and stands out on a flat wall too. | None |
| **Reverse Direction** | Reads the profile from the other side of the strip. Needs a **Profile**. | Off |
| **Reverse Depth** | Flips the profile's bulge: a round becomes a cove. Needs a **Profile**. | Off |
| **Depth** | 100% is the full round (or the full **Profile**); lower values flatten it toward a chamfer, higher ones bulge it further out, and negative ones bend it inward. There is no limit either way. Takes effect with **Segments** 2 or more, or a **Profile**. | 100% |
| **Mitering Style** | Edge Bevel: how strips meet where three or more come together. **Default**: a rounded corner, its rows wrapping around in an even grid. **Neutral**: a rounded corner whose lines run straight up into it. **Uniform**: rows nest as smooth arches under a pointed arch. **Pinch**: rows meet in V seams under an arch pinched to a point. Needs **Segments** 2 or more. | Default |
| **Even Width** | Edge Bevel: every strip stays as wide as the value you typed, sharp corners included. Off: strips get narrower toward a corner that is sharper or wider than a right angle. On shapes with only right angles both look the same. | On |
| **Parallel** | Edge Chamfer: keeps each new edge the offset away from the original edge, also where an edge you didn't select splits the flat surface at a corner. | — |
| **Stop At Edge** | Edge Chamfer: the whole chamfer stops growing where the first of its new points meet on an edge between them, or where one reaches the end of its edge. A tight spot holds back every edge you selected; the **Offset** you typed stays as it is. In **Width** mode each point stops by itself. Off: points moving toward each other cross. | — |
| **Auto Weld** | Edge Bevel: the whole bevel stops growing where its new points first meet, or where one reaches the end of its edge, and the points that met become one. Bevel all the edges of a cube this way and each side closes to a single point. The **Inset** you typed stays as it is. Small rounds that close on the way don't stop the rest. Off: an **Inset** that passes the end of an edge is refused, and sides moving toward each other cross. Edge Chamfer: merges new points that land on another point; points that meet where the chamfer stops always merge. | Off |
| **Clean Shading** | Edge Bevel: the sides keep the shading they had, so flat ones look flat, and only the bevel looks round. The shape is the same either way. It stores the shading in the mesh's vertex normal map, which doesn't follow later changes to the shape, so turn it on for your last bevels. | Off |
| **Edge End** | Edge Chamfer. **Profile**: an inner end keeps its point. **Triangle Fan**: it slides along the edge beyond and closes with triangles. | Profile |
| **Boundary Extend** | A selected open edge (one with a polygon on one side only) has no corner to cut, so it grows a strip of new polygons instead, in line with its polygon and as wide as the **Inset** or **Offset** (in **Width** mode, as wide as the sides of a square corner's bevel). **Segments** sets its rows; **Square** makes one row. Strips that meet at a corner join up. Off: open edges are left as they are. | On |
| **Use Material**, **Material Name** | Gives the new polygons a material. Type a name, or click **▾** to pick one of the scene's materials. Off: they take the material of the polygons beside the edge. With **Segments** 1, a new cylinder's rim takes the material of its cap; with more, half of the rows take each side's. Where three edges meet, each piece of the corner takes the material of the polygon nearest to it (Edge Chamfer with **Segments** 2 or 3, Edge Bevel with 2 or 4). | Off |

The greyed rows (**Sharp**, **Coplanar** and the others below them) aren't available yet.

## Tips

- On a scaled item, the distances you type are in the mesh's own units: 0.2 on an item scaled by 2 looks like 0.4 in the scene. Dragging still follows the pointer.
- Where a bevelled loop turns a corner, every row turns it mitred, like a picture frame, whether the corner points out or in. A gentle turn makes the bevel a little narrower there; a square turn keeps the full width.
- An edge you didn't select that only splits a flat side makes no difference at an outer corner of three or more bevelled edges: the corner is the same as on a whole side, and that edge now ends at it. This is for **Mitering Style** Default and rounded bevels. At other corners, such as those of a sunk shape, the new point slides along that edge, unless the bevel would then fold over itself. There, too, you get the whole side's corner.
- Where a single bevelled edge ends at a corner that other edges run into, such as a side split into triangles, the old corner goes and each of those edges ends just short of it, also when the side is slightly bent there. Where the sides slope steeply, or with **Edge Shape** Square or Sharp, the corner point stays.
- Where a bevelled chain turns onto an edge that lies flat, such as an inset's diagonal, the rows round the bend evenly, sliding the full Inset along the edges beside it.
- A wide bevel pushes nearby points along their edges, or across the polygon beyond when they sit on a straight line, only as far as it needs. Corners of the solid stay where they are.
- Small rounded corners that a wide bevel would fold over close to a single point instead. So do points packed closer together than the **Inset**, such as the corners of a letter cut in with a Boolean.
- Edge Bevel also works at an edge three polygons share. The flat strip goes between two of them and the third one is cut back beside it. That takes **Segments** 1 and the other options at their starting values. Where the polygons on the edge itself face opposite ways, use **Flip** or **Align** first. Edge Chamfer can't work on such a mesh yet.
- If a large flat side looks smeared after a bevel with **Segments** 2 or more, turn on **Clean Shading** while you bevel. Afterwards, **Recalculate Vertex Normals** does much the same for the whole mesh, but it also smooths edges you didn't bevel, unless they are hard edges.
- The new polygons fill the space the two faces give up in the UV map. Where the edge is a UV seam, they stay joined to one of the faces and run a little past it, which can cover a neighbouring island if they are packed tight.

- To make an open sheet or shell bigger, select its open edges and use Edge Bevel: with **Boundary Extend** on, each one grows in line with its polygon and the corners stay joined. An Edge Bevel step in the Mesh Stack can't work on open edges yet; an Edge Chamfer step can.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
- [Bevel (polygons)](../modeling/polygon-bevel.md)
- [Profiles](../modeling/profiles.md)
- [Vertex Bevel](../vertex/vertex-bevel.md)
