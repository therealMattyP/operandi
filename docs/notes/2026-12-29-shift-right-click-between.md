## What's new

- **Shift+right-click** a vertex, edge or polygon to add it and everything between it and the last one you selected: the rest of the line, ring, row or rectangle, in one undo step. A plain right-click still opens the menu.
- **Between** (**Shift+G**) leaves two edges alone when they are not on one line or side by side. It used to select every edge of that direction in the rectangle they span.

## Build log

- #2822, SRB-01 to SRB-09, branch shift-right-click-between.
  `selections/select_between_click.rs` (`Command::SelectBetweenClick`),
  `viewport/select_click.rs` `fill_between_click`. Between itself changed for
  edges only (SRB-09; the rectangle was measured for polygons). Tests:
  `select_between_click.rs`, `fill_between_click_tests.rs`.
  Mouse Regions Trigger Selections keeps the plain right-click; with Shift
  the fill wins. Open: a tool that is on, and picks on several meshes
  (docs/questions/shift-right-click-between.md). Not hand-checked.
