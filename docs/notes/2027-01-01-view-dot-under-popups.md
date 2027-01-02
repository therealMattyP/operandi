## What's new

- The small **dot** in a view's corner no longer shows through the Dynamic
  Toolbox (hold **Space**) or any other pop-up, menu or window on top of it.

## Build log

- #3204: a view's dot and its hover outline are drawn in the view's own layer
  (`window_layout/panel_dot.rs` `paint_view_dot`) instead of the shared
  overlay above every pop-up. The UV view paints its dot after its content
  (`uv_view.rs`). Presses, drags, the menu and the dock guide are unchanged.
  Test: `a_popover_covers_the_view_dot`. Not hand-checked.
