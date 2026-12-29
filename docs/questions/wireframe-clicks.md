# Clicking in a Wireframe view

A click on vertices and edges, and the highlight before it, follow
WFP-01..11, 13, 14, 40 and 41 (`viewport/wireframe_click.rs`, 2026-12-26).

- **WFP-Q01 (answered 2026-12-26, WFP-40).** Shift+click adds and Ctrl+click
  removes every vertex a plain click there would take, near and far. Edges
  weren't measured: they follow the same principle as our own rule (WFP-41).
- **WFP-Q02 (measured, WFP-20..22; decided 2026-12-26: a deliberate
  difference).** In Wireframe the reference picks polygons by their wires, and
  the middle of a face picks nothing. The maintainer keeps ours: a click
  anywhere on a polygon picks the front one, and a lasso reaches both sides.
- **WFP-Q03 (measured, WFP-11; built 2026-12-26).** In solid views a click
  takes every visible vertex within reach, and still only the closest edge.
- **WFP-Q04 (answered 2026-12-26, WFP-30..33).** Any movement paints, and a
  stroke takes at each spot what a click there takes: the closest edge, every
  vertex within reach.
- **WFP-Q05 (open).** Polygon Selection decides the click's reach (WFP-10).
  Does it decide the paint stroke's too? Until it's measured a stroke in
  Wireframe always reaches the far side.
- **WFP-Q06 (open).** At a corner several edges are the same distance from
  the pointer. WFP-05 is read literally: all of them are selected.
- **WFP-Q07 (open).** With Shortest Path Mode on, what does a click in
  Wireframe take, and where does the path start when it takes several
  vertices? Until it's measured a click in that mode picks the one nearest
  visible element, as before.
- **WFP-Q08 (open).** Vertices of several meshes within reach, not all of
  them active: which does a click take? Until it's measured it stays on the
  mesh of the nearest vertex, or on the active meshes if that one is active.
- **WFP-Q09 (open).** Does a paint stroke over vertices in a solid view take
  every visible one within reach at each spot? Only its edges were measured
  (WFP-34). Until then the press takes them all and the stroke adds the
  nearest at each spot, as before.
