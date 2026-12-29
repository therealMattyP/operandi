## What's new

- **Element Move** works in **Items** mode: drag anywhere to move the selected
  items. **Pivot** moves only their pivots, and **Child Compensate** leaves their
  children where they are.

## Build log

- Element Move in Items mode (branch element-move-items, on top of
  element-move-options; EMV-51, EMV-55..58). Before, it dragged mesh elements in
  Items mode too. The edit is `transforms/element_move_items.rs`; the press and
  handle are in `viewport/element_handle.rs`. Scripts that name an element still
  move that element in any mode. Drag Snap and Topology Pen are unchanged. Open:
  EMV-Q20..Q23 in `docs/questions/element-move.md`. Not hand-checked.
