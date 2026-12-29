## What's new

- **Twist** keeps twisting when you drag round its ring more than half a
  turn, for as many turns as you like. It used to flip to the other side.

## Build log

- #2639, TWT-01..03 (measured from the reporter's recording).
  `viewport/handle_drag.rs` `rotate_axis_drag` carries on from the previous
  sample for Twist only; plain Rotate and the other presets on it still take
  the short way round, because theirs isn't measured. Tests:
  `twist_counts_whole_turns_round_the_ring_and_back`,
  `plain_rotate_still_takes_the_short_way_round`. Not hand-checked.
