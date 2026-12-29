# Curve Item on the curve deformers: hand test (deformer sources step 5)

Use the QA build with its own data folder. Write down anything that looks
or behaves wrong, with the step number; each finding becomes a fix and a
regression test.

Following a moved, keyed or deformed curve item, save/reopen, deleting
the curve item, undo and the commands are covered by core's
`curve_deformer_items.rs`. This list is what needs eyes and a mouse.

## Set up

1. New scene. Make a tall thin box (about 0.2 × 2 × 0.2 m, standing on
   the origin, 20 segments up its height) as mesh **Column**.
2. Add a second mesh item, **Path**, and draw an open curve in it that
   starts at the origin and swings out sideways (Curves tools).

## Pick the curve item

3. Select Column. Mesh Stack ▸ Add Operator ▸ Deformers ▸ **Spline
   Deformer**. In its Properties, **Curve Item** sits above **Curve
   Index** (UIC-93) and reads **(none)**.
4. Open **Curve Item**: a dropdown of the scene's mesh items (UIC-88;
   note whether it has the filter field of UIC-42). Pick **Path**. The column bends along the
   curve at once.
5. Cmd+Z: Curve Item goes back to **(none)** and the column is straight
   again (one undo step). Cmd+Shift+Z brings the bend back.

## Live follow

6. Item mode: select Path and drag it with the Move tool. The column
   follows every frame of the drag, smoothly.
7. Switch to point mode on Path and drag one curve point: the column
   bends with the new shape while you drag.
8. Key Path's position at frame 0, move to frame 24, move Path and key
   again. Scrub and play: the column rides the curve.

## Edge cases

9. Set **Curve Index** to 3 (Path has one curve): the step's row turns
   red with a message naming the count. Set it back to 0.
10. Delete Path. The column stands straight, the step's row says the
    Curve Item is gone, and **Curve Item** reads **(missing item)**.
    Undo brings Path and the bend back.
11. Repeat 3-6 with **Curve Constraint** (Strength 50%): the column is
    pulled half way onto the curve, and follows Path when it moves.
12. Save, close and reopen: Column is still bent along Path.

## Command

13. Open the command line and type
    `operandi.curveDeformer.query`: the step is listed with
    `"source":"item"` and Path's id. Type
    `operandi.curveDeformer.clearCurve` with the step selected in the
    Mesh Stack: Curve Item goes back to **(none)** (UIC-164).
