## What's new

- A damaged Alembic or glTF file no longer closes Operandi when you import
  it: you get a message and your scene stays as it was.

## Build log

- Damaged files can't take Operandi down on import (audit 2026-12-24, item 6,
  branch safe-imports). `interchange/damaged_file.rs` `guarded` turns a
  reader's panic into an import error on the thread that asked, so scripts
  and Preferences > Defaults work as before; it is logged, not reported as a
  crash. Alembic's C++ library can crash outright, so `operandi-alembic`
  `helper.rs` reads in a helper process (the app started again). Tests: core
  `damaged_files.rs`, `operandi-alembic` `tests/helper.rs`,
  `a_damaged_file_is_a_message_and_changes_nothing`. Not tried: OpenUSD's
  C++ reader with damaged files; the helper on macOS and Windows.
