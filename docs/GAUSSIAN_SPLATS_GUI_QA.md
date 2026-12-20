# Gaussian Splats — GUI check (about 5 minutes)

QA build from branch `gaussian-splats`. Use a real 3DGS capture (a `.ply`
from Postshot, Nerfstudio, gsplat or the Inria trainer; a few hundred
thousand to a few million splats) and an ordinary mesh `.ply`.

1. File > Import the capture: a scene with one "Gaussian Splats" item
   named after the file, its box at once, "Reading the file..." in the
   **Gaussian Splats** tab, then the splats. The app stays usable while it
   reads. Shift+A frames it. Importing the mesh `.ply` still gives a mesh.
2. The capture is upright (Flip Axes on). Turn Flip Axes off: it turns
   upside down; Ctrl+Z.
3. Orbit and zoom: soft splats, no holes, no grainy dots far away. Orbit
   fast: the order catches up within a frame or two, no flicker when
   still, never inside out when you look from the other side.
4. View-Dependent Color off and on: highlights change with the view when
   on. Size, Softness, Opacity, Exposure, Saturation, Tint: each shows at
   once; Ctrl+Z undoes each in one step.
5. Put a cube in front of the splats: it hides them. Check in Perspective
   and Top.
6. Cleanup: Hide Below Opacity 10 %, Hide Floaters, Hide Above Size, Color
   Key on the sky, Crop Volume with Fit to Splats then a smaller box,
   Sphere, Invert Crop. Each hides only in the viewport.
7. Bake Cleanup to PLY...: pick a new file. The item now shows the new
   file with the cleanup off and looks the same. Open the baked file in
   another splat viewer (e.g. SuperSplat): same splats, colours intact.
8. Max Points 200,000 on a big capture: reads again, coarser but closed.
   Move, rotate and scale the item; hide and show it with its eye.
9. Save, close, reopen: same file, settings and look. A missing file or a
   non-3DGS `.ply` picked with Browse: an error under the file field, no
   crash.
10. Speed: orbit a capture of 2–3 million splats. Is it smooth? Note the
    frame time and the graphics card.
11. Deform: select the item, Mesh Stack > Add > Deformers > Twist. The
    capture twists; splats along the twist turn with it, no gaps or
    smeared streaks. Drag Angle: the view stays responsive and catches up.
    Add Polygon Bevel instead: refused with a message.
12. Transform Effector, then scale its effector item 3 times along X:
    splats get longer along X, not sparser. Turn the step's eye off: the capture is back as read.
13. Make Proxy: a "... Proxy" point mesh appears under the item. Put a
    Transform Effector (or bind a skeleton with Rigid bind) on the proxy
    and move its effector item: the splats follow and turn. Clear Proxy: they stop.
    Undo brings each step back.
14. Bake with a deformer on: the new file shows the deformed capture when
    loaded on its own (Add Item > Gaussian Splats, pick the baked file).
