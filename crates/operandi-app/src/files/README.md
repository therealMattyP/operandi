# `files/`: open, save, import, scenes and reports (app)

Everything that touches files from the app: File menu commands, native
file panels, import and export dialogs (interchange, USD, kit importers),
several open scenes, projects, recent scenes, crash recovery, the update
check, the Image Viewer (the Render window's history) and bug, idea and
crash reports.

## Start here

- `file_commands.rs`: `scene.*` File commands (New, Save, Save As,
  Export, Close, Import).
- `lw_files.rs` runs `operandi.lwFile` (core `interchange::lw_files`).
  `lw_files/progress.rs` runs a `background:true` material bake on an
  immutable snapshot. Cancel and final publication share one lock.
- `scenes.rs`: several open scenes as root rows of the Items list.
- `import.rs`, `import_into.rs`, `interchange_ui.rs`,
  `usd_import_dialog.rs`, `kit_import_ui.rs`, `kit_structure_ui.rs`:
  importing. Loading happens away from the `Editor`; only
  `commit_import` publishes the result.
- `export_selected_ui.rs`: Export Selected Layers (Items list row menu);
  the rules are core's `interchange/export_selected.rs`.
- `file_chooser.rs`: native Open/Save panels (through `rfd`).
- `open_documents.rs`: files the OS asks us to open (double-click, Dock).
- `project_ui.rs`, `project_files.rs`: projects in the app.
- `image_viewer.rs`, `image_viewer_ui.rs`: the Image Viewer.
- `bug_report.rs`, `bug_report_capture.rs`, `report_bug_dialog.rs`:
  reports. Everything is user-initiated; the app never sends anything by
  itself. `native_crash.rs` catches Windows crashes outside Rust;
  `startup_failure.rs` shows Windows' "Operandi couldn't start" box for a
  crash before the first frame; `startup_log.rs` writes the hidden
  console's output to a log file per launch (`windows_console.rs`);
  `mac_crash_report.rs` pulls the key lines out of a macOS crash report.
  `stdio_guard.rs` keeps macOS/Linux running when the launcher stops
  reading stdout/stderr (prints would otherwise crash with "Broken pipe").
- `timeline_audio_ui.rs`: File > Load Audio to Timeline… and the missing
  sound file note.
- `system_open.rs`: opens a link or file with the default app. Use it
  rather than `cmd /C start`, which breaks links with `&` on Windows.
- `update_check.rs` (+ `_ui.rs`): update check and its prompts.
- `update_install.rs`: Install Updates: download, checksum, unpack, swap on quit.
- `update_admin.rs`: the Windows swap in a folder only an administrator may change (Program Files).
- `app_environment.rs`: launch inputs and paths (data folder, dev data).
- `file_error.rs`: what a failed Save or Open tells, a dialog for a person and
  an error for a script, macro or the MCP bridge.
- `recent_scenes.rs`, `image_decode.rs`, `resource_write.rs`, `about.rs`.

## Testing

`scenes_tests.rs`, `file_chooser_tests.rs`, `file_error_tests.rs`,
`drop_files_tests.rs`, `import_transaction_tests.rs`, `journal_tests.rs`,
`bridge_recovery_save_tests.rs`.

## Gotchas

- Every file write goes through the safe writer in
  [`operandi-files`](../../../operandi-files/README.md) (temp file, sync,
  rename).
- A failed Save or Open is loud: a dialog with the reason, and the scene
  stays dirty.
- The crash-recovery journal forces each write to disk, so it must not
  write every frame (`journal_tests.rs`).
- Never run tests or QA builds over a real user data folder; use
  `OPERANDI_DEV_DATA`.
