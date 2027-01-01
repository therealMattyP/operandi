## What's new

- **Rigs:** a Math, Expression or other rig node that's turned off, or that
  divides by zero, now gives 0 to what it drives. Before, the driven value
  went back to its own. Rigs that relied on that will look different.

## Build log

- Off modifiers give 0 and run first, so a wire that is on to the same
  channel wins (`rig_eval.rs` `channels_stage`; RNB-25, RGM-50). Math divides
  to 0 (`value_nodes.rs` `divide`, RNB-20). A formula's infinity goes on to
  the next node; a driven channel gets 0 (RNB-21, RNB-23, ours). A node on a
  loop still gives no value. Jason chose this on 2026-12-31 (RLN-Q02).
  Tests in `tests/rig_logic.rs`. Not hand-checked.
