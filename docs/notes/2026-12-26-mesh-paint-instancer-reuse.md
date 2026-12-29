## What's new

- **Mesh Paint Instancer** keeps adding to the same Instancer when you paint with the same mesh again, instead of making a new one for every stroke.

## Build log

- #2228, MPR-01..08: `duplication/painted_instancer.rs` (moved out of `replicator.rs`). Not measured: docs/questions/mesh-paint-instancer.md. Tests: `tests/mesh_paint_instancer.rs`. Not hand-checked.
