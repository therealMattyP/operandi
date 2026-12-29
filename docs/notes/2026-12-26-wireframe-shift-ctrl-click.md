## What's new

- In a **Wireframe** view, **Shift**-click adds and **Control**-click removes
  vertices and edges on the far side too, the same ones a plain click there
  would select.

## Build log

- WFP-40 (vertices, checked by hand by the maintainer) and WFP-41 (edges, our
  own rule): `viewport/wireframe_click.rs` `click_hits` no longer depends on
  the keys; `select_at` removes the extra hits on Ctrl. With Shortest Path
  Mode on, clicks and the highlight keep to one visible element, because the
  path runs between the last two picks (WFP-Q07, open). Tests:
  `wireframe_click_tests.rs`. Not hand-checked.
