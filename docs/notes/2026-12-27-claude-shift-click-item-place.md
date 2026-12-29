## What's new

- **Shift**-click on a shape in the **Create** tab numbers the new item when
  the name is taken: **Cube**, then **Cube (2)**. The new item goes just above
  the selected one in the **Items list**, under the same parent, instead of
  always at the bottom. The shape still appears at its real size at the work
  plane's center, even under a moved or scaled parent.
- **N** with several items selected puts the new mesh next to the one you
  picked first.

## Build log

- Measured rules PCL-20..23 and PCL-22f, NI-11 for **N**. One place for it:
  `primitives/unit_insert.rs` `new_unit_mesh`. Tests:
  `crates/operandi-core/tests/unit_item_place.rs`. Under a hidden parent the
  shape is made hidden instead of refusing the click. Tooltips say "at the
  work plane's center", which is where it goes (PCL-24). Not hand-checked.
