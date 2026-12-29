# Set to Work Plane (#858)

## Acceptance criteria

1. Setup > Set > Work Plane is the only location of the two immediate, bindable buttons (MWP-03/50/52/53, UIC-03/160/210).
2. Position matches the fixed plane origin and preserves world rotation and scale. Rotation matches the full plane frame and preserves world position and scale. Automatic uses the world origin and axes (MWP-01/02/04).
3. Vertex, Edge and Polygon mode target the items that own the selected components and move whole items. An empty selection makes no edit or undo step (MWP-13/14). Invalid or locked targets leave the entire edit unapplied.
4. Multiple items match independently in world space, including selected parents and children. Unselected children follow ordinary item transforms (MWP-30–33).
5. In Center or Pivot mode, the buttons match that frame while keeping mesh points and children in place. The explicit commands match the same frame in any mode (MWP-11/12/53).
6. One click is one undo step for all targets. Undo, redo and native save/reopen agree. Auto Key follows normal transform-channel rules (MWP-40/41).

## GUI pass

- Select an edge loop and click **Setup > Work Plane > Align to Selection**.
- Switch to **Items**, select a locator and click **Setup > Set > Work Plane > To Work Plane Position**. Check that the locator lands at the loop’s center.
- Click **To Work Plane Rotation** and check its axes. Undo twice and redo twice.
- Type `operandi.workPlane.matchPosition` in the command entry. In the Input Map, look up the same command.
- Press End and repeat with the automatic plane. Open the Mode bar’s Work Plane pop-up and verify its existing controls.
