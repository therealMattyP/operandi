## What's new

- **Tips** can stay open as a panel: **Window > Panels > Tips**. Dock it, put it
  in a tab or float it like any other panel.
- **Tips** remembers which ones you have seen. Operandi starts with a new one,
  newest first, and with none once you have seen them all.

## Build log

- Tips panel (`PanelKind::Tips`, branch tips-panel, Jason 2026-12-31, UIC-334):
  `tips_window/` draws the same tip at the panel's width. While the panel shows,
  no window opens at launch; an open window hands its tip over.
- Seen tips: `tips.json` keeps `seen` (every tip shown). A file from before it
  counts its news and the tips up to `lastTip` as seen. Each tip file has an
  `added` day, which gives the order. Someone new gets the file order.
- Tests in `tips_window/tests.rs`:
  `a_launch_shows_only_tips_not_seen_yet_newest_first`,
  `an_older_file_keeps_what_was_seen`,
  `the_panel_shows_the_launch_tip_and_no_window_opens`,
  `opening_the_panel_takes_over_from_the_window`, `the_panel_fits_any_width`.
- Not hand-checked on a Mac or Windows.
