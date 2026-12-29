# Lit buttons: GUI checks

Branch `claude/lit-button-transparency`, UIC-23. Any scene.

1. Turn on Snapping, Symmetry, a falloff and Polygons mode, and pick a tool
   in the tool bar. Each lit button shows a slightly see-through accent with
   a thin, solid accent rim. The rim is crisp and even on all four sides,
   also on the small icon buttons left of Vertices.
2. Light two buttons that sit side by side: each keeps its own rim.
3. Preferences > Display > Colors, drag **Lit Button Transparency** from 0
   to 90: the lit buttons follow while you drag, the rims don't change. At 0
   the fill is the solid accent.
4. At 25%, pick Charcoal, then None More Black: text on lit buttons is easy
   to read.
5. Set 60%, quit and reopen: still 60%. **Reset Panel** on Colors puts it
   back to 25%; Reset Panel on Defaults > UI leaves it alone.
6. Ticked boxes, tab markers and accent text look as before.
