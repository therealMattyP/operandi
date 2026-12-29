## Build log

- `operandi.on` in huge scenes: after one command, the look for changes
  compares only the items that command touched (the item list's trail,
  `stamped_items.rs` `may_differ`), not every item. Several commands between
  two looks, or items added, removed or reordered, still compare them all.
  `kits/scene_changes.rs` `touched_items`. Tests:
  `a_look_from_the_touched_items_finds_what_a_full_one_does`; speed probe
  `look_speed_probe`.
