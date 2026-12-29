## What's new

- **LXO scenes** bring their **actors and actions** with them: open a
  character with a walk, a run and an idle and switch between them under the
  timeline.

## Build log

- LXO import of actors and actions (spec actors-actions v3, AF-01..09, branch
  actors-from-scene-files): `crates/operandi-core/src/lxo/actor_import.rs`.
  `actions.rs` now keeps each layer's number and the layers it builds on, and
  no longer takes a pose's layer for the setup layer. Tests in
  `tests/lxo_animation.rs`, on files the tests write. Not tried on a real
  scene file.
- Counted in the report until they're built: poses, action layers, driven
  actions.
