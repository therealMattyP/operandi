## What's new

- The **tool set** buttons at the top left stay put, all seven showing, while
  you drag the tool bar wider or narrower.

## Build log

- The tool set segment keeps Open's shipped width at every tool bar width
  (UIC-197, branch claude/still-tool-sets); before, only Compact and
  Collapsed did, so the buttons folded into "▾" during the drag and popped
  back at the end. The "▾" menu had no way left to appear and is removed.
  `window_layout/tool_set_segment.rs`. Test:
  `dragging_the_bar_never_moves_the_tool_sets`. Not hand-checked.
