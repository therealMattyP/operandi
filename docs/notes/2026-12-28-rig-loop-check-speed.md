## What's new

- **Rigs with long chains of linked items** are much faster to show and
  edit in the **Schematic**.

## Build log

- The loop check (RG-02) and the evaluation order went through every piece
  for every channel; now they look channels up (branch
  claude/rig-loop-check-speed, `rigging/channel_graph.rs`). 50 items in a
  chain with all nine transform channels linked, unoptimised Linux build,
  with #2650 merged: deleting a wire 2,059 ms before, 22 ms now; drawing
  the page 1,539 ms before, 10 ms now. Same answers:
  `random_rigs_loop_and_order_as_before` compares with the old search on
  2,000 random rigs. Not hand-checked.
