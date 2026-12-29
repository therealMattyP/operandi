# Body muscles and Mirror Muscle: GUI check (branch muscles-stage2-c-body-muscles)

Use the QA build with its own data folder. Animate layout, Rig tab.

1. Bound ACS3 Biped (docs/AUTO_RIG_GUI_QA.md). Select the rig, **Rig tab
   ▸ Add Body Muscles**. The "Muscles" group under the rig holds 16
   muscles: Bicep, Tricep, Forearm_Top, Forearm_Under, Thigh_Front,
   Thigh_Back, Calf and Pectoral, each _L and _R, red wires.
2. Mesh in wireframe; look from the front, side and top. Each muscle
   lies along its limb, **inside** the skin, at a believable thickness,
   and left mirrors right. Write down any that poke out, sit on the
   wrong side, or are far too thin or fat (name and which way).
3. One Cmd+Z removes all of it; Cmd+Shift+Z brings it back. Running
   **Add Body Muscles** again adds nothing and makes no undo step.
4. New scene, same rig: **Add Arm Muscles**, make Bicep_L's Radius
   obviously bigger, then **Add Body Muscles**. 16 muscles, Bicep_L
   still has your Radius, no doubles.
5. Animate context. Fold an elbow: bicep fattens, tricep thins. Fold a
   knee: Thigh_Back fattens, Thigh_Front thins. Point a foot: the calf
   fattens. Tip a hand up and down: the forearm's top and underside
   trade. Bring an arm forward across the chest: the pectoral fattens.
   The skin swells over each and never spikes or caves in.
6. Select Bicep_L, change Radius and Bulge, move its "Bicep_L Start"
   anchor a little. **Rig tab ▸ Mirror Muscle**. Bicep_R takes the same
   values and its Start anchor moves to the mirrored place. One Cmd+Z
   undoes all of it.
7. Mirror Muscle with an elbow bent, on a frame that isn't the first:
   the twin still lands mirrored in the rest pose.
8. Empty scene: **Add Muscle** with nothing selected, move both
   locators to +X, select the muscle, **Mirror Muscle**: a "Muscle
   Mirror" appears on the −X side with its own two anchors. Run it again
   after changing the first: nothing new, the twin follows.
9. Mirror Muscle with no muscle selected: a plain message, nothing
   changes.
10. Open `Muscle-Demo-Body.opscene` and play: both elbows and knees
    fold and stop hard; biceps and the backs of the thighs bulge and
    wobble, then settle. Record the short GIF from here (MU-83).
11. Save, close, reopen a scene with body muscles: all as saved.
