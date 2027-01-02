## What's new

- **Items list**: the row under the pointer shows a small **x** at its right end. Click it to delete that item.

## Build log

- Delete x on the row under the pointer (#3203, UIC-147, branch items-row-delete-x).
  `controls/tree_list.rs` `row_delete` (opt in with `TreeRow::delete_tip`),
  `items/items_tree.rs` `delete_item_row`. Tests: `items/item_row_delete_tests.rs`.
  The x is a painted placeholder, not a studio icon.
