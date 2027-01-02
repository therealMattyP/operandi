## What's new

- **Items list**: the small **x** that deletes the item under the pointer has its own icon.

## Build log

- Studio icon for the Items list's delete x (UIC-147, UIC-139, follows #3211),
  branch items-delete-x-icon. Scene `tools/icon-studio/icons/item-list-delete.opscene`,
  drawn by `row_delete` in `controls/tree_list.rs`: faded while the pointer is on
  the row, in full on the x itself.
