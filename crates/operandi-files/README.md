# operandi-files

Operandi's one safe file writer. Every save of a scene, image, export or
bake goes through `write_atomic` or `write_atomic_with`: the new contents
go to a uniquely named temporary file beside the destination, are flushed
to disk, then renamed over the old file. A save either fully replaces the
old file or leaves it untouched.

- Prefer `write_atomic_into` (and `write_atomic_unsynced_into`) when the
  writer can stream into a `File`: write, flush and (on Windows) rename
  all go through the one handle that created the temporary. Gotcha
  (#1586): on Windows, opening a just-written file again can be refused
  with "Access is denied" for longer than our retries while a scanner
  reads it; scene saves failed that way. `write_atomic_with` (a writer
  that needs a path) still reopens it.

- Also: `read_whole(path, limit)` (read with a size cap) and `size_text`.
- `refuse_next_write_on_this_thread` lets tests simulate a failed save.
- Rule: don't write user files any other way. A new save path should call
  this crate.
- Tests are at the bottom of `src/lib.rs`. `scripts/check-fast.sh` runs
  them when this crate changed.
