## What's new

- **Unbevel** takes back bevels with any number of rows, and whole beveled shapes with their corners. Select the long edges along the bevel, or the short edges across it at both ends.
- **Unbevel** no longer damages the mesh when it can't take a bevel back. It says so and changes nothing.
- Edge commands that remove points work when points or polygons are still selected from another mode.

## Build log

- Reported by Jason on a die (every edge beveled, four rows). It only knew one-row bevels: with several rows it refused, and with every edge of a cube beveled it said it worked and left 16 points (one row) or 128 (four) instead of 8.
- New file `edges/unbevel.rs`. Each set of points that came from one old point goes where the planes of the flat faces around it meet (UNB-10, 11, 24, 25, 27, 28). The old one-row method stays as the fallback where the neighbours aren't flat.
- `publish_edge_edit` drops the point selection when points went and the polygon selection when polygons went, because their numbers no longer mean the same ones. Undo brings both back.
- Ours, not the reference's: selecting the long edges, and closing corners where three bevels meet. Not built: `docs/questions/unbevel.md`.
- Tests: `crates/operandi-core/tests/unbevel.rs`. Not hand-checked.
