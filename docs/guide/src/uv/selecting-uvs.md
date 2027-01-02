<!-- help-ids: ; template: concept ; since: 0.1.2 -->
# Selecting UVs

In the UV view you select UVs with the same clicks as in a 3D view, in
Vertices, Edges or Polygons mode.

## Navigating the UV view

With the native **Mouse Navigation** preset, **Alt** + left drag pans
and **Alt+Control** + left drag zooms. On a Mac, you can also hold **Cmd**
with **Alt** to zoom. Other presets, including **Custom**, use their
**Pan** and **Zoom** bindings from **Preferences > Input**. The UV view
stays flat during a tumble gesture. The mouse wheel zooms about the
pointer in every preset. Navigation works the same with a tool on.

## The grid

The grid runs from -1 to 2 in U and V, so there is room to lay pieces out
around the texture's own square, 0 to 1, which is a little lighter. Main
lines are 0.1 apart, with a finer grid between them, and the darkest lines
are the tile borders. The numbers on the axes count every 0.2, or only the
whole numbers when you zoom far out. Each tile shows its UDIM number in its
lower-left corner.

To carry the grid across the whole view, wherever you pan, turn on
**Fill Grid** at the top of the UV view. In a narrow view, the buttons that
don't fit there are under the **»** at the end.

## With a Mesh Stack

The UV view shows the same step of a **Mesh Stack** as the 3D view: the
finished result, or the step or **Base Mesh** you picked in the list. It
follows every change to the stack, and what you click in one view is
selected in the other. It never draws the ghosted mesh.

To change UVs, turn on **Edit Base Mesh** first: edits on a stack's result
are refused, and the status line says so. The lasso there works in the
**Freeform** and **Rectangle** styles, not yet in **Circle** or **Ellipse**.

## Points along a UV seam

A point on a UV seam shows up as more than one dot in the UV view, one on
each side of the seam. Clicking a dot in the UV view selects **that dot
only**. The point counts as selected in the 3D views too, but a UV tool
(Move, Rotate, Scale ...) moves just the dots you picked, and the tool's
handle sits at them in the UV view.

- **Shift**-click another dot of the same point to add it.
- **Ctrl**-click (**Cmd**-click on a Mac) a dot to drop it.
- Paint and lasso selection in the UV view work the same way, dot by dot.
- Selecting a point in a **3D view** selects all of its dots.
- Dots that sit exactly on top of each other are picked together, since
  you can't tell them apart.

A selection command that doesn't work dot by dot (Select All, Grow,
switching mode ...) selects the points whole again. Dot picks are not
saved with the scene: a reopened scene has those points selected whole.

## Open the UV context menu

Right-click in the UV view. In **Vertices**
mode, the menu offers **Align Up**, **Align Down**, **Align Left** and
**Align Right**. **Edges** adds **Sew** and **Move and Sew**. In
**Polygons** mode, use **Flip**, **Rotate**, **Mirror**, **Cut**, **Copy**,
**Paste** or **Delete**. Right-drag to lasso UVs. The menu works with
**Move**, **Rotate**, **Scale**, **Element Move** or **Slide** on: the
tool closes for the edit and starts again on the result.

**Flip** reverses the selected UVs left to right. **Rotate** shifts their
values one polygon corner along. **Mirror** reflects them across U = 0.5.

## Copy, cut or paste polygon UVs

1. In **Polygons** mode, select the polygons whose UVs you want to copy
   or cut.
2. With the pointer over the UV view, press **Ctrl+C** to copy the UVs or
   **Ctrl+X** to cut them. Cut removes the UVs from the active map.
3. Select the same number of destination polygons in the order you want
   them matched. Press **Ctrl+V** over the UV view.

Over a 3D view, these shortcuts act on geometry.

## Related

- [Fit UVs](fit-uvs.md)
- [Select Error UVs](select-error-uvs.md)
- [Flip U and Flip V](flip-uvs.md)
