## What's new

- **Python scripts and kits** can show their progress in a window with
  Cancel. Canceling undoes everything the script did.

## Build log

- Kit platform design step 2, section 2.2: `operandi.progress` and
  `operandi.Cancelled`. Scripts that end with any other error keep their
  edits, as before.
- Rolling back undoes the script's steps and drops them from Redo
  (`Rewind` in `operandi-python/src/lib.rs`). Reports of progress join the
  steps so far into one, so Max Undo Level can't drop the first ones; if
  the history was trimmed anyway, the status line says that changes remain.
- The kit import's progress window and this one share
  `dialog_place::progress`.
