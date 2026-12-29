## What's new

- **Big scenes** use less memory after a selection drag or a long run of
  edits: the undo history no longer keeps extra copies of meshes you didn't
  change.

## Build log

- Jason's painting checks, 2026-12-27: "the undo memory count missed
  something" while dragging a selection. When the idle packer had packed a
  mesh, `Editor::shed_open_copies` gave every item list its own fresh copy of
  the item and missed `selection_start`, the scene a selection drag began
  with. The lists' trails still called those items unchanged, so the short
  count skipped them, and each copy opened a mesh of its own when it was
  read. Now one sweep (`static_mesh::ListSweep`) gives an item one
  replacement in every list, `selection_start` included, and the count trusts
  a trail only between lists that went through the same sweeps
  (`StampedItems::replaced_since`). The debug check no longer excuses scenes
  with a packed mesh. Tests, in `undo_memory_budget.rs`:
  `a_mesh_packed_during_a_selection_drag_is_counted`,
  `items_shed_from_several_steps_stay_shared`,
  `a_scene_copy_the_packer_missed_is_counted`,
  `an_item_put_back_as_it_was_is_not_charged`. Not hand-checked.
