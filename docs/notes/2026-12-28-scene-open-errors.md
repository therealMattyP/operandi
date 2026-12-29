## What's new

- A script or an AI app that opens a missing or unreadable file gets an error. Before, a dialog opened and stopped everything after it, and a script carried on in the scene that was open before. The same goes for a scene that can't be saved.

## Build log

- Failed opens and saves from a script, macro or the MCP bridge (#2788, branch scene-open-errors). `files/file_error.rs` `report_file_error` sets the line's error unless a person runs it; a missing file of any kind stops in `refuse_missing_file`; `request_open_path` says why it refuses behind a dialog. Notices about changed materials or missing sound go in the status line there. Tests: `files/file_error_tests.rs`, `a_failed_open_or_save_does_not_hold_up_the_next_call`. Tried in the running app on Linux: a bridge call and a Python script on a missing file, and the dialog for a typed line.
