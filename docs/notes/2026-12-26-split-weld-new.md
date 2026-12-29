## Build log

- `duplication/duplicate.rs` `weld_new` (the copy tools' Merge Vertices) is
  split into one function per step, ahead of #2212. No behaviour change: old
  and new gave the same result on 40,000 random welds (check not kept).
