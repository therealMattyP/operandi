## What's new

- **Shape buttons on the Create tab** show a small badge while you hold
  **Shift** or **Control**: a tiny mesh cube means a new mesh item, a gold
  ruler means a 1 m shape in the mesh you have. They replace the tiny
  "Item" and "Unit" text.

## Build log

- Asked for by the maintainer after #2642 (UIC-27): one badge drawn over any
  icon, so no shape needs its own Item and Unit icons.
  `window_layout/button_badge.rs`; Item reuses `item-list-mesh`, Unit is the
  new studio icon `badge-unit`. Forms still say `"tag": "Item"`, and other
  tags ("Opt", "Len", "Free") stay text. Tests:
  `a_badge_stays_in_its_cell_and_leaves_the_icon_readable`,
  `only_item_and_unit_have_pictures`, and the held-key tests now count
  badges. Not hand-checked.
