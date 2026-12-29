## What's new

- Hold **Down Arrow** to keep shrinking the selection, just as holding
  **Up Arrow** keeps growing it.

## Build log

- #2619: a held key only repeated Select More (#1851's exception).
  `input_devices/key_dispatch.rs` `REPEATS_WHILE_HELD` now lists Select Less
  too. Key toggles and the sticky Drop key weren't the cause. Down mirrors
  Up at the reporter's request: our own choice, not measured. The other
  shortcuts stay one step per press until a held key is measured. Test:
  `held_select_less_key_keeps_shrinking_the_selection`. Not hand-checked.
