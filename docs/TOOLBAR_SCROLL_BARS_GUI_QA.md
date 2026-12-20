# Tool Bar Scroll Bars: GUI check

Preferences > Defaults > UI > **Tool Bar Scroll Bars** (off by default).
Use a QA build with its own data folder (`OPERANDI_DEV_DATA`) and a window
short enough that the Deform tab's tools don't all fit.

1. Fresh data folder: the setting is unticked and the tool bar looks and
   scrolls exactly as before (no bar; wheel, drag, flick, arrows).
2. Tick it. A thin scroll bar appears at the right of the tools, next to
   the tab strip. No button, name or key sits under it.
3. Drag the bar's handle down and up: the tools scroll with it. Click the
   bar's track above or below the handle: the list moves.
4. The wheel, dragging the tools, a flick and the top/bottom arrows still
   work, and the arrows don't cover the bar's ends.
5. Pick a short tab (everything fits): no handle shows, and the buttons
   don't jump sideways when you switch between short and long tabs.
6. Drag the bar's edge to Compact: the icon column is a little wider and
   the icons are whole. Collapsed: the pop-out of a long tab has the bar
   too, and is a little wider.
7. Untick it: everything is back as in step 1 at once.
8. Quit and reopen: the setting is kept. `pref.value ui.toolbar_scroll_bars`
   over MCP reads and sets it.
