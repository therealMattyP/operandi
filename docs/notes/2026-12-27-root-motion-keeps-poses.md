## What's new

- **Root Motion** on an Auto Rig no longer changes the character's pose. Turning it on or off keeps every controller's position, its keys and its space.
- Planted feet can follow the character in **Cycle Mode** without new keys: see "Bring planted feet along in Cycle Mode" on the guide's Auto Rig page.

## Build log

- `operandi.acs.rootMotion` ran Build Skeleton on a built rig, which puts every controller at rest and every space on Default. It now adds or removes only its own joint, controller and counter (`rigging/acs3_root_motion.rs` `add_to_built`, `remove_from_built`). Tests: `toggling_keeps_poses_curves_and_spaces`, `toggling_makes_the_same_rig_as_a_build` (every preset but the car).
- Cycle Mode leaves World-space controllers alone, as ACS3 does: in its `base_rootMotion.lxp` the counter transform is the parent of the Base socket only, and World is "no parent" in `modox/dyna_parent.py`. Kept. A heel given the counter as an added space cycles with the body; turning Root Motion off moves that space to the Base. Test: `a_planted_heel_that_follows_the_counter_keeps_its_walk_and_cycles_with_the_body`.
- An explicit Build Skeleton still resets poses and spaces. Not hand-checked in the app.
