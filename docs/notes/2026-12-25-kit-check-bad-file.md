## What's new

- Checking a Modo-style kit no longer stops at one file Operandi can't
  read. The report names the file, line and reason, and checks the rest.

## Build log

- `kits/kit_reference.rs` `import`. An unreadable index.cfg is still an
  error. Test: `a_file_that_cant_be_read_is_a_note_and_the_rest_is_checked`.
