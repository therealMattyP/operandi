## Build log

- The snapshot bake tests no longer fail on a Linux computer whose process
  numbers pass a million (branch steady-bake-distance, tests only):
  `snapshot_bake_tests.rs` `new_distance` made an Occlusion Distance from
  the process number, and that setting stops at 1,000,000. It held up the
  automatic bug fixer's fixes for #3209 and #3210.
