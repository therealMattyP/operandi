# Section Cut: GUI check (about 5 minutes)

1. A few closed boxes and a sphere, one poking into another. Add Item >
   Volumes > Section Cut: a 1 m box at the origin, selected.
2. Move and scale it over the shapes with the render preview on: the cut
   follows, cut faces are filled and flat, no gaps or flicker along edges.
   The 3D view shows only the box.
3. Properties: drag Radius (one undo step), turn Show Box off (the box
   goes, the cut stays), hide the item with its eye (the cut goes).
4. Shader Tree: a Group with Item = Section Cut and a white Material
   inside: every cut face turns white. Own Material off: the objects'
   colours again.
5. Turn Clip Enable off (Material > Rays) for one object: it stays whole.
6. A second Section Cut touching the first: one hole, no wall between.
7. Final render with Cycles, and with Storm if the kit is there: the same
   cut. Save, close, reopen: the same settings.
