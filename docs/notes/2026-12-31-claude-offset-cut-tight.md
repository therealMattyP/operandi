## What's new

- **Offset Cut** fits its strip into tight places. Between two holes, inside
  lettering or beside a sharp edge the strip gets narrower just there, and the
  status line says how wide it is at its narrowest.

## Build log

- Step 3 of Offset Cut (#928). `rungs.rs` measures the room at each seam point
  and eases the width in and out; `cut.rs` reports where the strip still folds
  and `mod.rs` narrows it there and tries again. A tip where two strip edges
  meet gets one shared corner. When evenly spaced points leave no room, the
  seam's own points are used. `no_spikes` refuses a seam that turns back on
  itself (pipes that barely touch). Fourteen of the fifteen test shapes give a
  strip at some width, and a bevel at half its narrowest width is clean on
  every one; two overlapping balls that all but touch the box's edge are still
  refused at some widths. Tests: `offset_cut.rs`, `offset_cut_tests.rs`.
  Left for step 4: rows of polygons and a Mesh Stack step. Not hand-checked.
