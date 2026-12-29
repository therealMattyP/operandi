# Muscles: GUI check (branch muscle-deformer-demo)

Use the QA build with its own data folder. Animate layout, Rig tab.

1. Empty scene, nothing selected. **Rig tab ▸ Add Muscle** (or Add Item ▸
   Deformers ▸ Muscle). Two locators 30 cm apart and a "Muscle" mesh
   appear; the muscle draws as a wireframe capsule between them.
2. Move one locator toward the other: the capsule gets shorter and
   fatter live during the drag. Move it away: longer and thinner. Cmd+Z
   undoes the move.
3. Select the muscle in the Items list (it has the muscle icon; its wire is
   red, and a lighter red while selected). In Properties, under Item Transform, its
   Muscle step shows Start, End,
   Radius, End Radius, Sides, Segments, Offset Start, Offset End, Bulge,
   Tension, Jiggle, Stiffness, Damping, Show in Renders, and a **Rest**
   section with Length Now and **Set Rest**. Drag Tension up: the capsule
   fattens with nothing moving.
4. With the locators closer than at the start, press **Set Rest**: the
   capsule returns to its rest fatness at this length. Cmd+Z brings the
   bulge back.
5. Clear the Start picker: the capsule vanishes and the step's row shows
   its note ("Pick a Start and an End item: the muscle runs between
   them"). Pick it again.
6. New scene with an ACS3 Biped fitted and bound to a character mesh
   (docs/AUTO_RIG_GUI_QA.md). Select the rig, **Rig tab ▸ Add Arm
   Muscles**. A "Muscles" group appears under the rig with a bicep and
   tricep for each arm; the skinned mesh's Mesh Stack gains a **Muscle
   Push** step right after its skin. One Cmd+Z removes all of it.
7. Bend an elbow with the pose tool: the bicep fattens and the upper
   arm's skin swells over it; straighten, and the tricep side fills.
   Turn the Muscle Push step's eye off and on to compare.
8. Key the elbow from straight to bent over about a second, stopping
   hard. Set the bicep's **Jiggle** to 50%. Play: the bulge lags, goes
   past, and settles after the stop. Scrub to one frame from either
   side: it looks the same both ways.
9. F9: the muscles aren't in the render, the swollen skin is. Tick
   **Show in Renders** on one muscle and render again: that one shows.
10. Save, close, reopen: muscles, the push step, keys and jiggle are as
    saved.
11. Select a mesh and a muscle, **Attach Muscles** twice: one Muscle Push
    step, the muscle listed once.
