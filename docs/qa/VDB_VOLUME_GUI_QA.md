# VDB Volumes — GUI check (about 5 minutes)

QA build from branch `vdb-volume`. Use a real smoke or fire cache
(any `.vdb` with a density grid; one with a temperature grid for step 6)
and `fixtures/volumes/sphere.vdb`.

1. New scene. Items list > Add Item > Volumes > VDB Volume: a "VDB
   Volume" item with a unit-sized box while it has no file.
   The Properties panel shows the **VDB Volume** tab.
2. **Browse...**, pick the cache: the box takes the file's size at once,
   "Reading the file..." shows, then the smoke appears. The app stays
   usable while it reads. Shift+A frames it.
3. Orbit and zoom: the smoke is shaded and self-shadowed, no seams at
   brick edges, no flicker when still. Fly the camera inside the box: the
   smoke still draws.
4. Put a cube in front of and inside the smoke: the cube hides the smoke
   in front of it; inside, it shows through only where the smoke is thin.
   Check in Perspective and Top.
5. Move, rotate and scale the item; hide and show it with its eye. Unit
   Scale 0.01, Center on, Axis Order changes: the box and smoke follow.
6. Density Scale, Self Shadow, Light Direction, Emission, Temp Min: each
   change shows at once; Ctrl+Z undoes each one in one step.
7. Max Memory 64 MiB on a big cache: it reads again and looks softer, not
   broken. Reload File after replacing the file on disk: the new one shows.
8. Save, close, reopen: same file, settings and look. A damaged or non-VDB
   file named `.vdb`: an error under the file field, no crash.
9. Speed: orbit a big cache at the default 192 Ray Steps. Is it smooth?
   Note the frame time and the graphics card.
10. Deformers (VDB-Q2): select the volume, Mesh Stack > add Twist, then
    Bend: the smoke twists and bends, "Deforming the volume..." shows
    briefly; drag the angle: the last shape stays until the next is ready.
    Add a Linear falloff in the Twist's Falloffs slot: only part twists.
    Turn the steps off: the volume is exactly as read. Bevel can't be
    added. Ctrl+Z undoes each step; save and reopen keep them.
11. Make Proxy, add a Transform (or a skin) on the proxy: the volume
    follows. Clear Proxy: it stops. Shift+A frames the deformed box.
12. Use Scene Lights (Light section): Advanced view, Lighting Scene, add a
    red Directional light above the smoke. Turn it on: the smoke turns red
    on top and darker below. Add a Point light beside it and move the light:
    the bright side follows, without stutter. Put a large flat cube between
    the light and the smoke with Shadows on: the smoke under it goes dark.
    Lighting "Environment" or Default view: the item's own light again.
    Save, reopen: still on. Ctrl+Z undoes the switch in one step.
