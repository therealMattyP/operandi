## What's new

- **LXO render passes** no longer set channels to 0 that the pass leaves
  alone. Open the file again to get the right values.

## Build log

- Render pass import (spec actors-actions v5, AF-10, branch
  render-pass-placeholders): a pass's layer lists every channel its group
  carries, and the ones it doesn't change are marked 0x20 with the value 0.
  `lxo/actions.rs` skips those records now. Test:
  `channels_a_pass_only_lists_keep_the_scenes_values`.
