## What's new

- A **Playblast** no longer has wireframe lines and selection highlights
  over your shaded objects, nor the view's own buttons and axis widget. Set the view to **Wireframe** or **Hidden Line**
  if you do want the lines.

## Build log

- TL-71 records the view with its overlays hidden, but the Wireframe Overlay,
  the selection highlight and rollovers were still drawn. While a playblast
  records, both drawing paths drop the wire over filled styles
  (`viewport/view_world.rs`, `view_display_ui.rs` `projected_looks`), and
  `shows_selections` / `rollovers_on` are off. Wireframe, Hidden Line and
  Topology Mode keep their lines, because those are the picture.
  The view's header buttons, axis widget and corner labels are skipped too
  (`viewport/view_ui.rs`). Checked in the app on Linux.
  Test: `a_playblast_leaves_the_wire_and_the_selection_out`.
