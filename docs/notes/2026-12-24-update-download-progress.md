## What's new

- Downloading an update shows a progress bar, the same one as when you
  import a big file. Keep working behind it, hide it, or cancel the download.

## Build log

- Update progress window (#2335, branch update-download-progress).
  `files/update_check_ui.rs` `update_progress_window`, not modal; the bar is
  `kit_import_ui::progress_bar`, shared with imports. Cancel ends `curl`
  (`update_install.rs` `run_until_canceled`) and deletes the download. Tests:
  `a_download_shows_its_progress_hides_and_cancels`,
  `cancel_wins_over_an_update_that_just_finished`,
  `cancel_stops_the_program_and_errors_come_through`. The swap itself runs
  after Operandi has closed, so it still shows nothing.
