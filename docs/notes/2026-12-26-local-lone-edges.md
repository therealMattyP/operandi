## What's new

- **Local** action center: with several separate edges selected, **Scale Y** now makes every edge longer along itself, whichever way it points. **Move** and **Rotate** follow each edge's own directions too, so **Move Z** pushes edges on opposite walls apart.

## Build log

- #2178, LCE-10, LCE-11, LCE-20, LCE-21 and our own LCE-30 to LCE-33: `transforms/action_center.rs` `lone_edge_axes`, `relative_to_first`. Replaces AC-73 for lone edges among several pieces; AC-T73a now expects the first edge to turn about the world's Y. Open: docs/questions/local-separate-edges.md. Tests: `tests/action_center_lone_edges.rs`. Not hand-checked.
