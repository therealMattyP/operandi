# Muscles stage 3: GUI check (branch muscles-stage3)

Use the QA build with its own data folder. Animate layout, Rig tab.
Spec MU-100..122.

1. Bound ACS3 Biped (docs/AUTO_RIG_GUI_QA.md). Select the rig, **Rig tab
   ▸ Add Body Muscles**. The "Muscles" group holds 30 muscles: the stage 2
   sixteen plus Deltoid, Trapezius, Lat, Glute, Abs, Neck and Jaw, each
   _L and _R.
2. Mesh in wireframe; look from the front, side and top. The new ones
   lie under the skin where their names say: deltoid over the shoulder,
   trapezius from the back of the neck to the shoulder, lat from the
   middle of the back to under the arm, glute on the bottom, abs either
   side of the middle of the belly, neck from the breastbone to behind
   the ear, jaw on the cheek. Write down any that poke out or sit far
   too deep (name and which way).
3. Open a scene saved with the stage 2 body muscles (16) and run **Add
   Body Muscles** again: only the 14 new ones appear, nothing doubles,
   one Cmd+Z removes just them.
4. Animate context. Raise an arm: deltoid fattens, lat thins. Shrug a
   shoulder: trapezius fattens. Bend the chest forward: abs fatten.
   Swing a leg back: glute fattens. Open the jaw: the jaw muscle thins.
   Turn the head: one neck muscle fattens, the other thins.
5. Fold an elbow fully. The bicep and the forearm muscles now flatten
   against each other instead of passing through; the skin over them
   doesn't spike. Untick **Collide** on Bicep_L: it passes through again.
6. Add two muscles by hand (Add Muscle), side by side and overlapping.
   **Collide** is off on both: they pass through. Tick it on one: no
   change. Tick it on both: they flatten where they meet.
7. Select Bicep_L, set **Peak** to 70%: the fattest part moves towards
   the elbow, and so does the swell of the skin. **Mirror Muscle**:
   Bicep_R gets 70% too.
8. Open an older scene with muscles (Muscle-Demo.opscene): it looks
   exactly as before (Peak 50%, Collide off).
9. Play Muscle-Demo-Body.opscene after running Add Body Muscles on it:
   the frame rate is still comfortable (note it next to the stage 2
   number).
10. Save, close, reopen: Peak, Collide and all 30 muscles as saved.
