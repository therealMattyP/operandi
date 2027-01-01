## What's new

- **Tool handles** now show a short name on a see-through background, such
  as **Strength** or **Move X**, so less of your model is covered.
- **The center bar** at the bottom of the window, between the message line
  and **Command**, says what you can do: what dragging the handle under the
  pointer does, what **Ctrl** adds, and how to leave the tool.

## Build log

- `HandleTip` (`view/handle_tips.rs`) splits every handle's tip into a name
  and a how-to. A live tool's handle takes its name from the label it is
  drawn with, so Edge Extrude's handles now say Extrude and Width instead of
  Shift and Inset.
- `window_layout/center_bar.rs`: 18 points high. The views and any panel
  docked under them end above it. The line inside the view stays only for
  the older fixed-column layouts, which have no bar.
- The how-to stays in the bar while its handle is dragged.
- Tests: `center_bar_tests.rs`, `handle_tips.rs`.
