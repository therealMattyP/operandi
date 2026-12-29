## What's new

- Clicking near several vertices in a shaded view now selects every visible one
  within reach, not just the nearest. **Shift**-click adds and
  **Control**-click removes the same ones, and they light up first.

## Build log

- WFP-11 (measured; the maintainer's yes 2026-12-26): `viewport/wireframe_click.rs`
  `visible_points`, used by `click_hits` and `rollover_hits`. Hits stay on the
  first hit's mesh unless it is active (`on_the_clicked_mesh`, also in
  Wireframe): before, a far point of another mesh could take the selection
  over. Shortest Path Mode still takes one. WFP-20 is a deliberate difference.
  Open: WFP-Q08, Q09. Tests: `wireframe_click_tests.rs`. Not hand-checked, and
  not timed in a release build on a huge mesh.
