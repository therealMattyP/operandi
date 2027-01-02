# Key toggles (MN-02): GUI checklist (2026-11-19)

For Jason or Codex, on the QA build. Polygon mode, a polygon selected.

1. Hold W, drag in the 3D view, let go of the mouse, let go of W: the
   polygon moved, Move is off, you're back in plain selecting. One Undo
   takes the move back ("Undo Move").
2. Tap W (no drag): Move turns on and stays on, as before.
3. Hold W, start a drag, let go of W before the mouse: Move stays until the
   mouse comes up, then drops.
4. With Move already on, hold W, drag, release: Move stays on.
5. Hold W for a few seconds without moving (key repeat): Move doesn't
   flicker on and off.
6. Rotate (E) on, hold W, drag, release: Move did the drag, Rotate is back.
7. Same with a tablet pen stroke instead of the mouse.
8. Preferences > Input > Keys > Key Toggles off: hold W and drag, release:
   Move stays on (old behaviour). Survives relaunch.

## Sticky Drop key (pilot, 2026-12-21)

Polygon mode, a polygon selected, Move (W) on.

9. Tap Q: Move drops, as before.
10. Hold Q (Move drops), click another polygon, let go of Q: Move is back,
    its handle on the new polygon.
11. Hold Q, lasso a few polygons, let go of Q mid-lasso: Move comes back
    when the mouse comes up, on the lassoed polygons.
12. Hold Q for a few seconds without clicking, let go: Move stays dropped.
13. Hold Q, click a polygon, pick Rotate (E), let go of Q: Rotate stays.
14. Esc over the view with Move on drops it; holding Esc and clicking
    doesn't bring it back.
15. Try 10 with Bevel and Edge Bevel too.
16. Key Toggles off: hold Q, click, let go: the tool stays dropped.

## Taps and holds as separate keys (2027-01-02)

17. Input Map: search "hold". Suspend Tool says Hold Q, Show Dynamic Toolbox
    says Hold Space.
18. Put Drop on Space and clear Mini Properties; save. Tap Space drops the
    tool, hold Space shows the toolbox, hold Q pauses the tool and letting
    go brings it back.
19. On the Rotate row click +, press W, choose While held, Add Key, save.
    Tap W: Move. Hold W and drag: Rotate. Let go: Move is back.
20. Reset All to Defaults; save. Q and Space work as before.
