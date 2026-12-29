# IES lights in the Advanced viewport GUI check (branch viewport-ies-lights, #2008)

Use the QA build with its own data folder, and a build with Cycles for
step 6.

1. New scene. Add a plane about 6 m wide and a Photometric light about
   2 m above it, aimed straight down (its web shape points at the plane).
   Set the viewport to Advanced, Materials **Basic**, Lighting Source
   **Scene**.
2. Without a file the plane is lit evenly round the point under the
   light, like a Point light.
3. Browse... and load `fixtures/photometry/operandi-downlight.ies`. The
   pool of light tightens: the plane stays as bright straight under the
   light and gets darker toward the sides. The web shape and the lit
   area agree.
4. Load a real fixture file that isn't the same all round (a wall washer
   or an asymmetric street light). The lit area is lopsided the same way
   as the web shape. Rotate the light round its own axis (Z): the pattern
   turns with it, live while dragging.
5. Set Cone Angle to 60°: the light stops at the cone's edge like a Spot
   light; Soft Edge softens that edge. Set it back to 360°.
6. Render (Cycles) from the same view: the pattern on the plane matches
   the viewport (same side bright, same falloff). This is the check that
   the horizontal angles point the same way in both.
7. Two Photometric lights with the same file and a third with another
   file all show their own patterns. Turn Show Shadows on: each still
   casts its shadow.
8. Undo the file load: the light is even again. Save, reopen: the
   pattern is back.
