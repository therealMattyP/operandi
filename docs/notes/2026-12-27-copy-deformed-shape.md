## What's new

- **Copy** takes a bent, morphed or posed mesh as you see it at the current frame. Before, the paste had the mesh's original shape. With a Mesh Stack it takes the finished mesh, or just the polygons, edges or points you picked on it.
- **Cut** on geometry made by a Mesh Stack copies it and tells you nothing was removed. Before, it was refused.

## Build log

- Cut and Copy on deformed meshes follow the measured rules CPD-01..03, CPD-10, CPD-11, CPD-20 and CPD-22 (branch copy-deformed-shape, on #2647). `commands/clipboard/shown_shape.rs` `Editor::shown_shape`: the Mesh Stack's current result at the shown row with the selection made there (MSS-31), a skin's posed points, then a cloth's simulated points. A cloth's caches are read again before a copy, so a script that switches it off and copies at once gets the stored points. Tests: `tests/copy_deformed.rs`. Not measured: `docs/questions/copy-deformed.md`. Not hand-checked.
