# Action Center placement: hands-on checklist (step 7)

QA build of branch `ac-rewrite-7`. Start from a new scene with a cube
raised a metre or two off the ground and a second cube beside it, nearer
the camera in the **Front** view. Polygon mode, one face of the first cube
selected, **Snapping** off unless a step says otherwise. Every part works
the same with a left press beside the handle and with a right press; try
both. Open **Tool Properties** to read the centre's numbers.

## 1. Front, Top and Right keep the selection's depth (RBQ-1)
1. Choose **Automatic**, start **Rotate**. Note the handle's depth (Z in
   the **Front** view).
2. Turn **Snapping** on and press on a corner of the second cube. The
   handle snaps onto it, nearer the camera.
3. Turn **Snapping** off and press on empty space in the **Front** view.
   Orbit in **Perspective** to check: the handle is back at the selected
   face's depth, not at the second cube's.
4. Repeat in **Top** (the depth is the height, Y) and **Right** (X).
5. Repeat with **(none)** and with **Screen**.
6. In **Perspective**, press on the ground: the handle slides over the
   ground and keeps its own height, as before.

## 2. Automatic's main axis in Perspective (RBQ-2)
1. **Automatic**, **Move**, **Perspective** view looking down at the model.
   Press beside the handle. The status bar reads "Center placed; main
   axis Y".
2. Orbit to look along the ground from the front and press again: "main
   axis Z". From the side: "main axis X".
3. The handle's arrows don't turn, and typed X / Y / Z values move the
   selection the same way as before the press.
4. Set **Work Plane…** > **Plane** to **YZ**. The handle turns to the
   plane. Looking along world X, a press reads "main axis Y" (the plane's
   normal is the handle's green arrow).
5. Under **(none)** and **Screen**, and under **Automatic** in **Front**,
   **Top** or **Right**, a press says nothing about a main axis.

## 3. The 5 mm step (RBQ-3)
1. **Automatic**, **Rotate**, **Snapping** off. Press anywhere in
   **Perspective**: every number of the centre in **Tool Properties** ends
   on a multiple of 5 mm.
2. Keep the button down and drag (left button, **Automatic**): the handle
   moves in 5 mm steps. Zoom in close to see them.
3. **(none)**: the same step on each press.
4. **Screen**: the centre lands exactly under the pointer, on no step.
5. Turn **Snapping** on and press near a point that is not on a 5 mm
   position (move one a little first): the centre sits exactly on the
   point. Press on empty space out of reach of any snap target with only
   point snapping allowed: it lands on the 5 mm step again.

## 4. Nothing else changed
1. A right press still moves no geometry, keeps the selection and the
   Action Center, and a right drag doesn't move the centre.
2. With a **Linear** falloff, the right drag still sets End (press) and
   Start (release); in **Front** both ends sit at the selection's depth.
3. **Selection**, **Origin**, **Local** and the other fixed centres ignore
   presses, as before. **Element** picks, as before.
