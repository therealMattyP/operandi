# Several Shader Tree layers edited at once (MLE): GUI checks

Spec MLE-01..12 (2026-12-20). Start from a scene with a cube.

1. Add two Image Map layers and a Noise layer. Set Opacity 40 % on the
   first, 70 % on the others. Shift-click all three.
   → Properties: Name greyed; Enable, Invert, Blend Mode, Opacity,
   Ignore Scale Group and Locator once; Opacity reads (mixed); then an
   "Image Map" section and a "Noise" section.
2. Click Opacity, type 55, Return → all three read 55 %. One Cmd+Z → back
   to 40 / 70 / 70.
3. Drag the mixed Opacity field (box and arrows) → nothing changes.
4. In the Noise section tick Flow Noise → only the Noise layer changes.
5. Invert on for one layer only → the box shows a dash; click it → all on.
6. Blend Mode different on one layer → (mixed); pick any mode → all take it.
7. Two Checkers with different Color 1 → the swatch is a grey checker with
   "..." numbers; pick a colour → both take it.
8. Two Image Maps on different locators, Repeat U 1 and 3. Texture Locator
   tab → "2 Texture Locators", Repeat U (mixed); type 4 → both 4; Cmd+Z →
   1 and 3. Change Position X → each keeps its own Y and Z.
9. Select one layer → Properties look exactly as before (no sections, no
   (mixed)).
10. Save, reopen → values kept.
