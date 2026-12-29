## What's new

- A **VDB Volume** shows a file again when something rewrites it: the
  viewport picks up the new voxels and box within about a quarter second.

## Build log

- The volume cache keeps each file's size and modification time and checks
  shown files at most every 250 ms (volume plan stage 1, hook 2; branch
  volume-hooks-2-reload). `graphics/volume_cache.rs`. Tests:
  `a_rewritten_file_is_read_again_and_an_unchanged_one_is_not`. Sequences
  are checked only for the shown and read-ahead frames.
