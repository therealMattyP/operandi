<!-- help-ids: Edge Split, edge.split, Split Normals, edge.splitNormals, hardedge.set, hardedge.select, Vertex Normal Tools... ; template: tool ; since: 0.1.0 -->
# Split, Split Normals and Vertex Normal Tools

Commands that separate the mesh, or its shading, along edges.

## The commands

| Button | What it does |
|---|---|
| **Split...** | Cuts the mesh apart along the selected edges, so each side gets its own points. |
| **Split Normals** | Makes the selected edges shade sharp without cutting the mesh. |
| **Vertex Normal Tools** | Opens the Vertex Normal Tools palette: hard edges and the vertex normal map. |

## Gap and Cap Sections

Split has two settings:

| Setting | What it does |
|---|---|
| **Cap Sections** | Closes each side of the cut with a polygon. Works when the selected edges make a closed loop; other cuts stay open. |
| **Gap** | Opens the cut by this distance. Each side moves back by half of it. |

**Split...** opens a dialog with both. Choose **OK** to cut, or **Cancel** to
leave the mesh as it was. The dialog remembers your last values.

You can also set them in two other places:

- In the [Mesh Stack](../panels/mesh-stack-tool-steps.md), add an **Edge Split** step and
  set them in its properties. You can change them at any time.
- As a typed command, for example `edge.split caps:true gap:10mm`.

Points move along the edges beside the cut, so on slanted edges, and on the
outside of a corner, the opening isn't the same width everywhere. A point
stops when it reaches the end of the edge it moves along.

After Split nothing stays selected.

## Hard edges

Mark an edge as hard and smooth shading breaks there, in the views, in
renders and in exports that carry normals. The mesh isn't cut and needs no
vertex normal map. Type these commands in the command field:

| Command | What it does |
|---|---|
| `hardedge.set` | Marks edges as hard. |
| `hardedge.set soft` | Makes them soft again. |
| `hardedge.select` | Selects the hard edges. `hardedge.select soft` selects all the others. Add `mode:add` or `mode:remove` to change the selection you have. |

Which edges `hardedge.set` changes depends on the selection mode:

| Mode | Edges |
|---|---|
| **Edges** | The selected edges. |
| **Vertices** | Every edge that touches a selected point. |
| **Polygons** | The outline of the selected polygons. Edges inside the selection always go soft, and the open border of the mesh stays as it was. |
| **Items** | Every edge. |

With nothing selected, every edge changes. In **Polygons** mode every polygon
counts instead, so all edges go soft except the open border. With several
meshes selected, each one uses its own selection.

- One hard edge in the middle of a surface looks the same as before at both
  its ends, because the shading blends round the other side. Mark a line of
  edges, or a closed loop, to see a clear break.
- A vertex normal map wins. While the mesh has one, hard edges don't change
  how it looks.
- Subdivision surfaces ignore hard edges. Freezing keeps them, on the smaller
  edges.
- To shade as if there were none, turn off **Crease by Hard Edges** under
  **Smoothing** in **Properties**.

These marks are separate from the hard edges in **Vertex Normal Tools**, which
only shape the vertex normal map.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
