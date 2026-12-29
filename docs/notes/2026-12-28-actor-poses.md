## What's new

- **Poses**: store a character's pose under a name and key it again
  anywhere, in any action, with **Set** in the row under the timeline. Poses in
  **LXO scenes** come in too.

## Build log

- Poses (spec PO-01..11, AF-11, branch actor-poses): `operandi.actorPose.*`
  in `crates/operandi-core/src/anim/actors/poses.rs`, saved with the actor
  (`actor_poses.feature`), carried by File > Import and by duplicates. The
  panel part is `crates/operandi-app/src/anim/actor_poses_bar.rs`. Not
  hand-checked on a Mac.
- Ours on purpose: Edited means "not at the setup value" at any time, and an
  empty pose is refused with the reason (PO-03). After opening an LXO file the
  last pose is the active one, because the file doesn't say (AF-11).
