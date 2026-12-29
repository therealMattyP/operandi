## What's new

- **Boolean** has a new **Union All**: it joins the overlapping pieces inside
  one mesh into one clean skin, no second mesh needed. With several meshes
  selected, they all go into the one you picked first.
- The **Boolean** step in a **Mesh Stack** can run **Union All** without a
  **Driver Surface**.
- A mesh whose own pieces overlap can now cut another one with **Boolean**.

## Build log

- Union All follows BTY-01..09 (issue #2783, branch boolean-union-all), a
  driver's own overlapping pieces BTY-12. `slicing/boolean_pieces.rs` sorts
  an input's pieces into layers that don't touch (cavities stay with their
  solid) and joins the layers in order, with both engines. Tests:
  `tests/boolean_types.rs`. Open: BTY-Q01..Q03. Not hand-checked. Still to
  build from issue #2783: BTY-13..16, 21..25, 30..34.
