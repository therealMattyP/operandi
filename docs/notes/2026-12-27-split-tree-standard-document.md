## Build log

- `document_with` in `materialx/tree_standard.rs` is five functions now
  (`colour_pictures`, `nodes`, `see_through`, `normal_map`, `left_out`), so
  bump, patterns and the Hydra material can each change their own part. Code
  moved only; the documents it writes are the same (existing tests).
