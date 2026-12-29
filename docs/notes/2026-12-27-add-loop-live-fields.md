## What's new

- **Add Loop**: changing **Position**, or any other placement option, in Tool
  Properties now changes the loop you just made.

## Build log

- #2666, by UIC-78 (a changed value makes the live result again, one undo
  step). `edges/edge_panel.rs` `remake_add_loop`. With no live loop a value
  waits for the next one, as before; a click still sets Position (AL-06).
  Add Point has no live point after its click, so its Position is unchanged
  by this. Tests in `slicing/add_loop_slide_options_tests.rs`. Not
  hand-checked.
