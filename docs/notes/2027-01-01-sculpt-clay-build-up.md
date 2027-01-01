## What's new

- **Clay** builds up as you drag, instead of stopping at a fixed height. It slows
  down as you go over the same spot, and a new stroke builds on top.

## Build log

- CLB-01..11 (branch sculpt-clay-build-up, on top of sculpt-smooth-limit). Each
  dab aims Level above the surface as it is now, and the rise fades out at 0.35 x
  radius per stroke (`sculpt_clay.rs`). Ctrl keeps the old rule
  (`clay_cut_moves`). Tests: `tests/sculpt_clay_build.rs` holds the spec's
  numbers, all within 2 %. Open: `docs/questions/sculpt-clay-build-up.md`. Not
  hand-checked.
