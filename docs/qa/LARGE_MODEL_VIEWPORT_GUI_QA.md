# Large-model viewport GUI checks (2026-11-20)

Branch `large-model-perspective`. One pass with the QA app, any heavy scene
(not a model shared privately with the project).

1. **Maximise keeps the lens.** Quad layout, Perspective view: note how a
   box looks. Maximise (0), Restore, Maximise again: the box keeps its size
   and the perspective never gets stronger; the grid doesn't fan out.
2. **Old layouts heal.** Launch with a layout saved by an older build whose
   Perspective view had been maximised: it opens with a normal-looking lens.
3. **Field of view.** Over the Perspective view, hold Alt+Shift and roll the
   wheel: the perspective gets flatter one way and stronger the other, the
   orbit centre keeps its size, and "Field of View 58° · 22 mm" (changing)
   shows at the top of the view, then fades after about 1.5 s. The plain
   wheel still zooms. In Top, Front or Camera view it changes nothing.
   Quit and relaunch: the view keeps its field of view.
   Alt+Shift+middle-click puts it back to 58° · 22 mm with the same
   readout, the model keeping its size (not in the Maya preset, where
   Alt+middle pans).
4. **No polygon question.** Open a scene of 8M+ triangles and edit it: no
   Max GL Polygon Count dialog, and no Max GL row in Preferences > Display.
5. **Graphics memory note.** Only a scene near the card's memory budget
   shows "Graphics memory full: n items drawn as boxes" at the lower right
   and boxes its heaviest items; the mesh being edited stays solid.

## Instances of a big mesh (2026-12-02)

Branch `big-scene-instancing`. One pass with the QA app and a mesh of
25,000 polygons or more (any heavy model; not one shared privately with
the project). Window > Frame Time open: its "Rebuilt in the last n
frames" lines say "GPU mesh 0 ... uploaded 0.0 MB" when nothing was
built or sent to the card.

1. **Instances appear at once.** Item mode, select the mesh, Item >
   Instance several times and move each aside: each shows without a
   pause, and Frame Time stays at GPU mesh 0, uploaded 0.0 MB.
2. **Moving builds nothing.** Move, rotate and scale an instance with the
   tools, then drop the tool (Space): still GPU mesh 0. With branch
   `big-scene-picking` there is no pause either when the pointer next
   rolls over the view (without it, the picking data of the moved
   instance is rebuilt there).
3. **Uneven scale and mirror.** Scale one instance unevenly, and give
   another a negative scale on one axis: both shade correctly, neither is
   inside out.
4. **One instance's selection.** Polygon mode on one instance, select some
   polygons: only that instance shows them selected (a short pause the
   first time: it takes its own copy).
5. **An edit reaches every instance.** Still in Polygon mode, Move the
   selected polygons: the dragged instance follows live; let go, and every
   instance shows the change. Undo and redo: all of them follow.
6. **Hide and delete.** Hide the source: its instances stay. Show it,
   delete one instance, undo: everything draws as before.
7. **Out of view costs nothing** (branch `big-scene-out-of-view`). With
   several instances spread wide, zoom in on one so the others leave the
   view: Frame Time's frame gets shorter as they go. Orbit and pan so
   they come back: each is there the moment its edge enters the view,
   with no pop at the borders. In a Quad layout each view leaves out its
   own.

## Faded wire (2026-12-02)

Branch `faster-wire`. Fade Wireframe on Small Polygons on (the default),
a heavy mesh, a shaded style with the wire overlay on.

1. **Far away:** the whole mesh in view shows no fine wire, only its sharp
   edges and open borders. No thin contour line round it any more (that
   is the intended change). Window > Frame Time is clearly shorter than
   before with several heavy meshes in view.
2. **Zooming in:** the wire fades in smoothly as polygons grow on screen,
   with no patches of wire popping in or missing: the near part of a big
   mesh shows wire while its far part doesn't.
3. **Orbit and pan** with the mesh half out of view: no wire missing at
   the view's edges.
4. **Edit it:** drag some points in Vertex mode; the wire stays right
   during and after the drag.
5. **Uneven scale:** scale the item on one axis only: the wire still
   fades and shows as before.
6. **Fade off:** turn the preference off: every edge draws again.

## Fill by corner numbers (2026-12-02)

Branch `faster-indexed-fill`. A heavy mesh (25,000 polygons or more).

1. **Looks the same.** Item mode, every shading style in turn (Shaded,
   Advanced with a textured material, Vertex Map, Matcap, Solid), with
   shadows on in Advanced: the mesh looks exactly as before, smooth and
   faceted parts alike. Window > Frame Time is shorter with several heavy
   meshes in view.
2. **Selection.** Select the item, its instances, nothing: highlight and
   Item-mode outline as before.
3. **First edit.** Polygon mode on the mesh, select a polygon and move
   it: a short pause at the first edit of a mesh opened in Item mode is
   expected (it is built once to be patched); later drags are smooth.
4. **See-through.** Give it a transparent material or a Transparency
   Override: draws as before.

## Final render sharing the viewport card (2026-12-08)

1. Generate enough distinct meshes to approach an 8 or 12 GB card limit.
   Split the 3D view and point the cameras in different directions.
2. Start a final Cycles render on the viewport card. When the combined
   estimate or a reading crosses 85%, both views keep their own pictures
   and show the pause note.
3. Orbit one view and try dragging a mesh handle in the other. The stills
   hold. Edit a value in Properties, undo it, then redo it.
4. Cancel the render. Check the new camera angle and the edited mesh as
   drawing resumes. Repeat with a render that finishes. Run Preview and a
   CPU final render to check that the 3D views stay interactive.
5. On Vulkan, leave the CPU render result open with some items boxed under a
   3 GB limit. Keep the camera still. Check that visible, nearby meshes return
   in batches towards 92% usage. Raise the limit to 8 GB and check that any
   remaining meshes that fit return without moving the pointer.
