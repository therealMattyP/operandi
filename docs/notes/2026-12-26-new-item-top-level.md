## What's new

- Create Locator, **L**, the toolbox's Camera, Light and Mesh buttons and a
  typed `item.create` now put the new item at the top level, whatever is
  selected. With a child selected it used to join that child's parent and
  follow it around.

## Build log

- New command `CreateItem` (`editor/script_items.rs`) for `item.create`
  without a parent, built-in and kit item types alike (NI-01 to NI-03,
  measured 2026-12-26). It replaces `AddKitItem`. In the list the item comes
  after the top-level item the selection is in, as before for a top-level
  selection; the exact order is still an open question (NI-31).
- The Items list's Add Item button keeps today's placement: what it does with
  a child selected isn't measured yet (NI-30). New Mesh is unchanged.
- Tests: `create_without_parent_goes_to_the_top_level`,
  `a_created_item_never_joins_the_selected_items_parent`.
- Typing `item.create locator parent:<item id>` in the app was refused with
  the help text; it now works, as it did for scripts.
