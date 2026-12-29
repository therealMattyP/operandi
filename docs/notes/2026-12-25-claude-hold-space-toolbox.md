## What's new

- Hold **Space** to open the **Dynamic Toolbox** beside the pointer, and let
  go to close it. Click a tool while you hold Space to start it. A tap of
  Space still shows and hides **Mini Properties**, and **Ctrl+`** still opens
  the toolbox and leaves it open.

## Build log

- UIC-66: tap or hold of the Mini Properties key, `input_devices/space_hold.rs`
  (`HOLD_SECONDS` is the number to tune). A held popover is
  `PanelPopover::held`. The tap now acts on the key's release. Tool
  Properties that open by themselves wait for the release
  (`props_wait_for_toolbox`). Tests: `space_hold_tests.rs`. Hand-checked by the maintainer in the Mac test app.
