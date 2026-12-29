## What's new

- Scenes with thousands of items turn and edit smoothly again: the 3D view
  had become about twice as slow in them.

## Build log

- Onion skins (#2799) moved the look of a view's marks into `glyph_look`,
  which asked `Scene::highlighted_render_camera` for each item. That goes
  over every item, so the time grew with the square of the item count
  (Windows huge-scene nightly, scene c with 5,000 items: orbit frame 44 ms
  to 111 ms). The answer is now worked out once for all the marks of a view
  (`LookOnce`), as it was before. A test counts the lookups.
