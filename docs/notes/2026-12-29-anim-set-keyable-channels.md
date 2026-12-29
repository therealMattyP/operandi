## What's new

- **Python:** `operandi.anim_set` writes and clears every channel of an item
  that can hold keys, such as a camera's f-stop, also before it has a key.

## Build log

- `anim_set` asks the channel registry too (#2869, branch
  anim-set-keyable-channels). `anim/animation/script_anim.rs` `change`. Test:
  `writes_channels_that_have_no_keys_yet`. Tried in the running app on Linux.
