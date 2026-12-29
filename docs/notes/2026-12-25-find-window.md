## What's new

- **Find**: press **Cmd+F** (**Ctrl+F** on Windows and Linux) and type part of
  a name to find any command, item or material. Pick a command to run it, or
  an item to select it; Shift+Enter also moves the view to the item.
- Find also offers commands for the other selection modes. With polygons
  selected, **Edge Bevel** is under **Convert To Edges**: it bevels the outline
  of your polygons and keeps your selection.

## Build log

- Find window (UIC-333, branch find-window, Jason 2026-12-25):
  `window_layout/find_window/`. The commands come from the tool bar's and
  menus' forms, so a new button is found without more work. New default key
  Cmd+F (keyboard edition 9). Force Roll-Off doesn't close it. Over the Graph
  Editor the key stays the graph's. Tests: `find_window/tests.rs`.
- Convert To: tools that take points or edges use their own selection
  inference. Other commands borrow the converted selection
  (`selections/borrowed_selection.rs`: `borrow_selection`,
  `return_selection`), one undo step, nothing recorded for the borrowing.
  To polygons runs Convert to Polygons first and stops when that gives none
  (GitHub #86). Tests: `operandi-core/tests/borrowed_selection.rs`.
- Moved without a change in behaviour: `frame_views` out of `frame`,
  `pick_item_row` out of `item_click`, `role` out of `row_icon`.
- Not hand-checked on a Mac. Some commands have no icon yet.
