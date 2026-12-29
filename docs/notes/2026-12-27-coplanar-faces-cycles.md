## What's new

- **Cycles renders** no longer go dark or black where two faces lie exactly on
  top of each other, such as two boxes that cross with their fronts level. The
  later item or polygon shows, lit like the faces around it.

## Build log

- Discord report (2026-12-27). Each face shadowed the other: a ray leaving one
  hit the other at distance 0. `operandi-cycles/src/overlaps.rs`
  `separate_overlaps` finds overlapping triangles in one plane and moves one
  out by 32 to 64 float steps (4 to 8 thousandths of a millimetre at 1 m), in
  the render's meshes only. Copies move as a whole and keep sharing their
  geometry. Used by the viewport, Preview, final and MCP renders and preset
  thumbnails; not by kit renderers or texture bakes. Tests: `overlaps_tests.rs`.
- Cost on 4 cloud cores: 2M-triangle sculpt 0.23 s the first time, 3 ms for
  later edits elsewhere in the scene (its hand-off takes 1.4 s); 8M 1.6 s and
  10 ms (6.1 s). Two 1M-triangle grids lying in each other: 3.2 s every time.
- Piles: of exact copies in one place only the top 4 are kept apart, and a
  face stops looking up once the faces over it add up to 8 times its area, so
  the work no longer grows with the square of the pile. 120 separate meshes of
  12,800 triangles in one place: 6 s. The ones buried at
  the bottom still share a place, which shows only from behind or through
  glass.
- Left: a tilted face over 1 km wide under a small item can still show some
  dark; a camera hundreds of times further away than the item is large can
  too. Not checked on a graphics card or by hand.
  Which face shows is our own rule, not parity (SPF-01..05):
  `docs/questions/overlapping-faces.md`.
