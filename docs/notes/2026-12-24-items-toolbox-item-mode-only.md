## What's new

- The **Dynamic Toolbox** in **Items** mode only holds tools that work on
  items. **Quick Align** and **Ground Align** are gone from it, since they
  need points, edges or polygons; **Match All** and **Unparent** are new.
- **Match** moves the right item: with several selected, the one you pick
  **last** stays put and the others match it. It was the other way round.
- **Center to Middle** and its neighbours, and **Unmerge**, now say in the
  status line what they did, or that there was nothing to do.

## Build log

- Items toolbox pass (the maintainer, 2026-12-24, branch
  items-toolbox-item-mode-only): `items_toolbox_tests.rs` presses every
  button of `toolbox.items` in Items mode and fails when one is refused or
  does nothing, so a tool for another mode can't come back.
- `item.drop` without a destination read the primary item as the first pick;
  it is the last (`Scene::picked_items`, as Parent). The Setup tab's Match
  buttons change with it. Not hand-checked.
