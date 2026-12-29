## What's new

- The Items list's **Add Item** now puts the new item just above a selected
  child instead of just below it. With several items selected it goes by the
  one you picked first, not the last.

## Build log

- Add Item order as measured (NI-13 to NI-18, answers NI-30):
  `Scene::place_new_item` in `scene_items/item_list.rs`; the first pick is
  `picked_items().first()` in `editor/dispatch_items.rs`. Top-level items,
  `item.create`, New Mesh and Retopologize are unchanged. Test:
  `add_item_goes_before_a_child_and_after_a_top_level_item`. Not hand-checked.
