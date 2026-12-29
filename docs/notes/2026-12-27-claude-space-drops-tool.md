## What's new

- **Space Bar** (Preferences > Input > Keys): choose what a tap of Space
  does. **Drop Tool and Change Mode** drops the tool that is on; with no tool
  on, it steps through Vertices, Edges and Polygons. Shift+Space then drops
  a tool first too. It starts as **Mini Properties**, as before, and holding
  Space still opens the Dynamic Toolbox.

## Build log

- #2653. New `input_devices/space_tap.rs`: the preference and the tap, moved
  out of `space_hold.rs`. It follows the Mini Properties key, whatever key
  that is.
- Measured: a tool on is only dropped, and the mode and the selection stay;
  the round and Items to Vertices; Shift+Space drops a tool first too. This
  was measured on the next-mode command, not with a real Space press.
- Our own choices: Dimensions running by itself doesn't count as a tool;
  Weld does.
- The one-time "Use Space for Selection Modes?" note still swaps the two
  keys. The tip about Space now points to this setting.
- UIC-66 has the new choice added.
- Tests: `space_tap_tests.rs`.
