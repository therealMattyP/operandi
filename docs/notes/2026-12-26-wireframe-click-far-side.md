## What's new

- In a **Wireframe** view, clicking selects vertices and edges on the far
  side of the mesh too. A click takes every vertex within reach, or the edge
  closest to the pointer, front or back, and what it will take lights up
  first.
- Dragging over edges in a **Wireframe** view selects only the edge closest to
  the pointer at each spot, so a small slip while clicking no longer grabs
  every edge around it.

## Build log

- WFP-01..10, 13, 14, 30..33 (measured 2026-12-26): `viewport/wireframe_click.rs`
  `click_hits` (used by `select_at`, the edge double-click and Select
  Through's press) and `rollover_hits`; `paint_selection` takes edges the
  same way. Polygon Selection now decides a
  click's reach as well; No Raycast reaches through solid views. Tests:
  `wireframe_click_tests.rs`. Not hand-checked. Left out:
  docs/questions/wireframe-clicks.md.
