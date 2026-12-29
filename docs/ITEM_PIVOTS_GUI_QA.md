# Item pivots: GUI check

New scene, one unit cube at the origin, **Items** mode, **Channels** panel
open. About three minutes.

1. Switch to **Pivot**, Move the pivot to the cube's front bottom edge.
   The cube doesn't move. **Position** still reads 0. **Pivot Position
   Compensation** and **Pivot Position** are listed above **Position**.
2. Back in **Items**, Rotate 90 about X: the cube tips over that edge.
3. In **Pivot**, Move the pivot to another edge. The cube stays, and only
   the pivot values change.
4. Rotate the pivot 30 about Y. The cube stays. **Pivot Rotation
   Compensation** and **Pivot Rotation** are listed below **Position**.
5. In **Items**, Rotate the cube: the pivot's marker doesn't turn.
6. Scale X by 2: the cube grows along its own X and doesn't lean.
7. Type a **Pivot Position X** value in Channels: the cube moves (it is
   meant to). Undo.
8. Switch to **Center** and move the center: the cube stays and the pivot
   goes along by the same amount. Undo. Then turn the center with
   **Rotate**: the center marker turns in place, and the cube slides over
   without turning (PIV-D01). It slides while you drag, not only at the end. Undo.
9. **Item > Transform > Reset All**: the cube is back at the origin and the
   pivot rows are still listed, all 0.
10. Undo, save, reopen: the cube, its pivot and the values are as saved.
11. Open a scene saved by an older build that has a moved pivot: everything
    is where it was.
12. Roll a cube as the guide's Centers and Pivots page describes and play:
    it rolls along the ground without sliding or jumping.
13. Key **Pivot Position X** at frame 0, go to frame 12 and drag the pivot
    in **Pivot** mode. Scrub: the cube stays where it is at every frame.

## Zero

14. Move, turn and scale a cube, then **Zero > All** in **Item Transform**:
    the cube stays, its Position and Rotation read 0 and Scale 100%, and
    **Position Zero**, **Rotation Zero** and **Scale Zero** are listed in
    **Channels**, each above its own row. Undo is one step.
15. Redo, then Move and Rotate the cube with the tools: it follows the
    pointer as usual.
16. Rotate it again and **Zero > Rotation**: there is still one **Rotation
    Zero**, and the cube stays.
