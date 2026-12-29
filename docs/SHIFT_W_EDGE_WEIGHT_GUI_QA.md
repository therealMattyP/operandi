# Shift+W Edge Weight: GUI check

Spec shift-w-edge-weights 2026-12-22 (SW-01..11). On a SubD (Tab) cube:

1. Edges mode, select two edges, press **Shift+W**. Nothing changes yet;
   the panel reads Edge Weight with Weight, Additive, Show Weight, Fine Steps.
2. Drag right anywhere in the view (not on the cube): both edges sharpen
   while you drag. Drag straight up/down: nothing changes. Drag left: softer.
3. Drag far right: Weight goes past 100 % and keeps going (the surface stops
   getting sharper at 100 %).
4. Turn on **Show Weight**: each weighted edge shows "NN %" near its middle.
   Turning it on changes no edge.
5. **Fine Steps** on: the same drag moves Weight much less.
6. Press **Q**, select another edge, **Shift+W** again: Weight shows the
   last value; the new edge stays as it was until you drag.
7. Polygons mode, one polygon selected, Shift+W + drag: its 4 edges get
   weighted. Nothing selected: every edge.
8. Items mode, Shift+W: still keys position.

## Show Edge Weights (view header)

- Fresh view: no edge is red, although edges carry weights. **Shift+W**: the
  weighted edges turn red; **Q**: they go back to plain.
- Right-click the Analysis button and tick **Edge Weights** (two
  boxes with a heavy edge between them): weighted edges are red in Vertices, Edges,
  Polygons and Items mode, and in Wireframe. Click again: plain.
- Viewport Properties > Active Meshes: **Show Edge Weights** follows the
  list and back. A second view keeps its own setting.

## Vertices mode (point weights, VW-01..06)

On a cube set to Catmull-Clark subdivision:

9. Vertices mode, select one corner, Shift+W, drag right to about 10 %:
   that corner of the smooth surface pulls out to a sharp point. Edge
   weights don't change.
10. Drag to about 30 % and raise the subdivision level: the point stays
    sharp up to level 3. Drag below 0: the corner is round again.
11. Save, reopen: the corner is still sharp.
12. Same on a Subdivision (Tab) cube: the weight is kept but the shape
    doesn't change. Show Weight shows nothing for points.
