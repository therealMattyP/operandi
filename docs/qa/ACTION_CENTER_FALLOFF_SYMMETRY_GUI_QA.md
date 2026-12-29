# Action Center, falloff and Symmetry: hands-on checklist (rule sheet v6, step 6)

QA build of branch `ac-rewrite-6`. Start each part from a new scene with a
cube subdivided a few times (so both halves have polygons), Polygon mode,
**Symmetry** X on.

## 1. A falloff fades both sides as mirror images
1. Select the same patch of polygons on the left and the right side.
   Choose **Automatic**, start **Move**.
2. Set a **Linear** falloff that runs across the + side only (start near
   the middle, end at the cube's + X face).
3. Drag up. Both sides rise the same amount point for point, fading toward
   the outside on each side. The handle doesn't move off its place while a
   **Rotate** or **Scale** is dragged with the same falloff.
4. Click in the view on the − side to place the centre there, and drag
   again. The fade stays the same on both sides (it is still read on the +
   side); only which side follows the drag directly changes.

## 2. A weight map falloff reads the mirror point
1. Paint a weight map on the + side only (leave the − side unpainted).
2. Select all, choose the **Vertex Map** falloff with that map, **Move** up.
3. Both sides rise by the painted strength, as mirror images. Without
   Symmetry only the painted side rises.

## 3. Local: mirrored clusters and the handle
1. Choose **Local**. Select one polygon on the + X side wall, then its
   mirror polygon on the − X side wall (the − side one last).
2. **Move**: the handle sits on the − side polygon. Drag each arrow: the
   polygon under the handle goes the way the arrow points, and the other
   one does the mirror image (blue: both go out from the cube, or both in).
3. **Rotate**: drag a ring. The polygon under the handle turns the way you
   drag; the other turns the opposite way round.
4. Select the + side polygon last instead: the handle sits on it, and the
   same drags work the same way from that side.
5. Type a value in **Move** X: the + side polygon moves by it along its red
   axis, the − side one as its mirror image.

## 4. A polygon across the mirror plane
1. Choose **Selection**. Select a long strip of polygons that crosses the
   middle of the cube's top (more of it on the + side than a single row).
2. **Scale**: the handle sits over the strip's + side part, and red runs
   along the whole strip, not across it.

## 5. Unchanged
1. Symmetry off: falloffs, **Local** and **Selection** behave as before.
2. **Twist**, **Swirl** and **Vortex** (Deform tab) still wring the mesh
   round the axis without pulling points toward it.
3. Undo and redo step through each drag above; **Esc** cancels a drag and
   leaves the mesh as it was.
