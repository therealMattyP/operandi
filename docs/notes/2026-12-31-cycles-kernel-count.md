## What's new

- On a Mac, the first **Cycles** start now counts the render kernels as they load, in the viewport, **Preview** and the **Render** window, so you can see how far it is.

## Build log

- Cycles' Metal device already says "12 / 80 render kernels loaded" while it waits. The bridge now
  passes Cycles' status text on (`report_live_progress`), `live.rs` `kernels_loaded` reads the count
  and `cycles_view.rs` `preparing_text` shows it. Other systems' kernels ship ready-made, so there is
  nothing to count there. Tests: `the_feed_counts_loaded_kernels_until_cycles_moves_on`,
  `cycles_view_counts_kernels_while_it_waits`.
- **Rerun `scripts/build-cycles.sh`** (ABI 57).
- By hand on a Mac: `live_start_on_a_mac_counts_kernels` (ignored) prints the counts of a real start.
  Measured on an M1 Max with a new app identity and an empty Cycles cache (busy machine, so rough):
  4 of 80 after 0.8 s, 72 after 19 s, 79 after 54 s, picture finished after 107 s. The last kernels
  are the slow ones, so the note says so from 75 on.
- Preview (F8) shows the count in its status bar and the Render window (F9) beside its buttons, through
  the new `OcControl.on_status` and `Progress.kernels`; `preview.rs` `kernels_text` is the one wording.
  Tests: `the_count_shows_while_kernels_load_and_goes_with_the_first_sample` (Preview),
  `the_render_window_counts_loading_kernels`, `a_render_counts_loaded_kernels_until_its_first_sample`.
