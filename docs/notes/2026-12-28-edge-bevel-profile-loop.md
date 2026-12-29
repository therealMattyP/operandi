## What's new

- Edge Bevel with a lopsided profile, such as Saw Notch, runs the same way all
  round a loop. One section used to come out flipped.

## Build log

- #2748, the Edge Bevel half; #2751 fixed Edge Chamfer. The code is the bug
  loop's from #2759 (`edge_bevel_junctions.rs` `reversed_strips`). A loop keeps
  the side its first strip had, so the other sections don't change. Test:
  `edge_bevel_keeps_a_lopsided_profile_even_round_a_loop`. Not hand-checked.
