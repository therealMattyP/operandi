## What's new

- **Tube** can follow the edges you select: pick them, start **Tube** and
  click **Use Selected Edges**. Separate runs of edges get a tube each, and
  loops close up. Good for quick pipes, trims and rims.
- **Tube** has **Straight**: straight pieces with clean corners instead of a
  smooth curve.

## Build log

- Tubes along selected edges (#3122, asked on Discord; the maintainer's go,
  2027-01-02, branch tube-along-edges). Our own addition, not a measured
  rule: the reference tool was measured and ignores selected edges. Runs
  join as in Edges To Curves (`edge_chains`). `TubeParameters` has
  `straight` and `more` (further tubes with the same settings); the view
  numbers the points through all of them. `primitives/tube_paths.rs`. Command:
  `Tube Along Edges`. Tests: `tests/tube_edges.rs`,
  `use_selected_edges_from_the_panel`.
- With Symmetry on, a tube whose path is its own mirror image isn't
  doubled. Mitres stop at 4 times the radius on very sharp turns. The
  10,000-point limit on a path is gone; the polygon budget covers it.
- A smooth closed tube through points that aren't flat still has all of its
  leftover turn in its last row, as before; only Straight shares it out.
- What the button sets for the edges (Segments 1, Closed, Caps, Straight)
  isn't carried to the next tube: `before_edges` keeps the earlier values.
