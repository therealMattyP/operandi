## What's new

- **Bevel** with **Auto Weld** closes an L shape fully, where it used to stop
  with an error.
- **Edge Bevel** no longer turns part of the surface over at a corner that
  points inward when the bevel gets wide.

## Build log

- Polygon Bevel Auto Weld: an outline that closes up onto a line everywhere
  at once joins all its points that arrived at one place, not only
  neighbours (`polygons/bevel_weld.rs` `plan`). Test:
  `auto_weld_closes_an_l_shape`.
- Edge Bevel: the round an inward corner opens into (issue #220) ends before
  the strip's other end (`edges/edge_bevel_junctions.rs` `cove_ends`), with
  and without Auto Weld. How much room it may take is our choice. Test:
  `a_round_at_an_inward_corner_stays_on_its_strip`. Not hand-checked.
