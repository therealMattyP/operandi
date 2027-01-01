<!-- help-ids: Cut Selection, Copy Selection, Paste Selection, cut, copy, paste, Paste Tool ; template: tool ; since: 0.1.0 -->
# Cut, Copy and Paste

**Cut**, **Copy** and **Paste** move or repeat the selected geometry through Operandi's clipboard. **Paste Tool** puts a copy wherever you click.

## How to use

1. Select the points, edges or polygons you want.
2. Press **Ctrl+C** (**Copy**) to copy them, or **Ctrl+X** (**Cut**) to
   take them out of the mesh.
3. Press **Ctrl+V** (**Paste**). The copy appears where the original was,
   selected, ready to move.

With nothing selected, **Cut** and **Copy** take the whole mesh, just like
other tools treat "nothing selected" as "everything". This works in
**Vertex**, **Edge** and **Polygon** mode.

**Copy** takes the mesh as it is bent, morphed, posed or simulated at the
current frame, and **Paste** adds it as plain geometry. If a
[Mesh Stack](../panels/mesh-stack-selections.md) makes the mesh, you get the
finished mesh, or what you picked on it. **Cut** can't take anything out of
geometry a Mesh Stack makes, so there it only copies; turn on **Edit Base
Mesh** to cut from the Base Mesh.

In **Item** mode, **Copy** takes the selected items, each with its child
items, the materials it uses and its animation. **Paste** adds them in the
same place in the world and selects them, in this scene or in another open
scene: switch scenes, then paste. **Cut** doesn't work on items: copy them,
then delete them. The **Paste Tool** places points, edges and polygons
only.

The same commands are the **Cut**, **Copy** and **Paste** buttons in the
**Edit and Measure** section of the **Main** tool tab.

## Paste Tool

1. Copy something first.
2. Hold down **Paste** in the **Edit and Measure** section, then pick
   **Paste Tool**.
3. Click in the **3D view**: each click adds a copy there.
4. Press **Q**, or click **Drop**, to close the tool.

## Paste Tool properties

| Name | What it does | Default |
|---|---|---|
| **Center** | Where the next copy goes (X, Y, Z). | where you click |
| **Size** | Scales the copy along X, Y and Z, about **Center**. | 100% |
| **Bias** | Moves the copy by this much after it is placed. | 0 m |
| **Apply** | Adds one copy at **Center**. |  |

## Related

- [Interface](../interface/window.md): the **Toolbox** and **Tool Properties**
- [Merge and Unmerge](merge-unmerge.md)
