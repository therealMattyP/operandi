# Cage Deformer: hand test (deformer sources step 6)

Use the QA build with its own data folder. Write down anything that looks
or behaves wrong, with the step number; each finding becomes a fix and a
regression test.

Identity, exact translate/scale/turn, a keyed, deformed and skinned cage,
strength, save/reopen, deleting the cage, Rebind and the commands are
covered by core's `cage_deformer.rs`. This list is what needs eyes and a
mouse.

## Set up

1. New scene. Add a sphere (about 50k points: 320 sides, 160 segments) as
   **Detail**. Add a box a little bigger than the sphere, 3 segments a
   side, as **Cage**.

## Add and bind

2. Select Detail. Mesh Stack ▸ Add Operator ▸ Deformers ▸ **Cage
   Deformer**. Properties shows **Cage** (none), **Strength** and a
   **Binding** section reading **Not bound**, with **Bind** greyed and its
   reason on hover (UIC-117).
3. Pick **Cage** in **Cage** (UIC-88; note whether the list has the
   filter field of UIC-42). The row says it isn't bound yet.
4. Click **Bind**. Bound reads **56 cage points** and the button becomes
   **Rebind**. Detail hasn't moved at all. Cmd+Z unbinds (one step),
   Cmd+Shift+Z binds again.

## Shape it

5. Point mode on Cage: drag one corner point outwards. Detail bulges
   smoothly towards it while you drag, without lag (watch the frame
   rate on the 50k-point sphere), and the far side barely moves.
6. Item mode: move, rotate and scale Cage with the transform tools:
   Detail goes with it exactly.
7. Set **Strength** to 50%: the bulge from step 5 halves.
8. Key Cage's position at two frames, scrub and play: Detail follows.

## Rigged cage

9. Make a long box cage around a long thin dense mesh, add a three-joint
   skeleton through it, **Setup** on, bind the cage's skin
   (Rig tab ▸ Bind), add a Cage Deformer on the dense mesh with the box
   as Cage and **Bind**, **Setup** off. Bend the middle joint: the dense
   mesh bends with the cage, staying inside it.

## Edge cases

10. Delete Cage: Detail goes back to its own shape, the step's row says
    the cage is gone and **Cage** reads **(missing item)**. Undo brings
    the cage and the bulge back.
11. Add a point to Cage (or delete one): the row asks for a Rebind and
    Detail passes through. Click **Rebind**: Detail stays put, and
    follows from there.
12. Save, close and reopen: the bulge is still there and dragging the
    cage still deforms Detail (the first frame may take a moment while
    the weights are worked out again).

## Command

13. Command line: `operandi.cage.query` lists the step with
    `"bound":true` and the cage's id (UIC-163). Select Cage then Detail
    and run `operandi.cage.add` on a fresh copy: the step appears bound.
