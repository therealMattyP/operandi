## What's new

- **Duplicate**, **Duplicate Hierarchy** and **Instance** put each copy in every
  item group its source is in, copied children too.

## Build log

- keKit port gap 22, rules KC-30 and KC-32 (branch duplicate-joins-item-groups).
  `Scene::join_groups_of` in `scene_items/item_groups.rs`, called by Duplicate
  (`many_items.rs`), Duplicate Hierarchy (`duplicate_hierarchy.rs`) and Instance
  (`duplicate_items.rs`). Dragging out copies (Duplicate Mode) isn't measured
  and is unchanged.
- Tests: `copies_join_their_sources_groups`,
  `copied_children_join_their_own_sources_groups`. Not hand-checked.
