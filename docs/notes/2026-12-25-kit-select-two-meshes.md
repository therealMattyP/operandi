## What's new

- **Scripts can select on several meshes at once.**
  `operandi.select(..., add=True)` on a second mesh keeps what is selected on
  the first. So does `operandi.select_items(ids, mode="add")`.

## Build log

- keKit port finding 8 (branch kit-select-two-meshes): the bridge's `select`
  and `select.item mode:add` went through `SelectItem` and `SelectItems`,
  which start a new selection. `AddItemSelection` adds an item as a
  Shift-click does, and makes an item that is already selected the active one.
- `select.item mode:add` now lists the earlier picks oldest first, as
  clicking does (finding 9). `select_items(ids)` gives the same order as
  before.
- Test: `select_add_keeps_what_is_selected_on_the_other_meshes`.
