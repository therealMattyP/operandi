## What's new

- In the **Channels** panel, dragging a channel's name straight up or down now picks the channel up, so you can drop it on a **Schematic** above or below the panel. Before, only a drag that started sideways worked.

## Build log

- #2605: `row_actions` in `controls/tree_list.rs` asked whether the pointer was over the row's name when the drag began. A quick vertical move has left the 17-point row by then. It now asks where the button went down. The list's drag-to-scroll was not the cause and is unchanged.
- Test: `a_vertical_drag_carries_the_channel` (`anim/channels_list_drag_tests.rs`), up and down, in a list that can scroll and one that can't.
