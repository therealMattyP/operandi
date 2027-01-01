## What's new

- **Updates on Windows** now install when Operandi is in Program Files:
  Windows asks for permission, as with any installer. Before, you were left
  with a downloaded zip.
- When Operandi can't update itself, a message says why.

## Build log

- Windows updater in folders only an administrator may change (branch
  windows-update-program-files): `files/update_admin.rs`; `this_place` sets
  `Place::admin` instead of falling back to the browser. The PowerShell
  script and its report are UTF-8 with a byte order mark, so a folder with
  accented letters works. Tests: `update_admin::tests` (the swap itself runs
  on Windows only), `a_folder_only_an_administrator_may_change_asks_on_windows`.
  The permission question still needs a hand check (UPDATE_CHECK_GUI_QA 11).
