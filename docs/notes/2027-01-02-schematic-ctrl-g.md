## What's new

- Ctrl+G over the Schematic now groups only the selected nodes. On Windows and
  Linux it also put the selected scene items under a new Group Locator.

## Build log

- `key_dispatch.rs`: over a Schematic panel, the chord the canvas reads itself
  (NG-215) no longer runs Parent to Group Locator too. Found while reviewing
  #3280; the rig level on main did the same.
