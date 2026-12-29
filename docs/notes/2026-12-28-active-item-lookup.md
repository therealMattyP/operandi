## What's new

- Grabbing a tool handle in a scene with thousands of items is fast again.
  It had become about twice as slow since 25 December.

## Build log

- Every tool-handle hit test asked several times for the active item
  (`pivot_request` -> `active_symmetry`, since #2306), and each ask walked
  the whole item list. `Scene::active` (`scene_items/scene.rs`) now goes
  through the id map, as `active_mut` did. No behaviour change. Found
  through the huge-scene test: scene b `move_point` and `first_edit` went
  from about 1.0 s to 2.2 s on the Mac. Test:
  `scene_budget::asking_for_the_active_item_does_not_walk_a_big_scene`.
  Mac before/after numbers still owed (branch active-item-lookup).
