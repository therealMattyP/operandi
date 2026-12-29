## What's new

- **Tips**: a small window at the start shows one tip at a time, about new
  features and what works differently here. The arrows go through them, and
  **Try It** opens the feature beside the window. Tick **Don't show this
  again** to turn it off; **Help > Tips** opens it any time.

## Build log

- Tips window (UIC-334, branch tips-window, Jason 2026-12-25):
  `window_layout/tips_window/`. A tip is a text file and a picture in
  `crates/operandi-app/assets/tips` (README there), listed by build.rs. What
  was seen is in `tips.json` (`Tips` in report_bug_dialog.rs). It waits for
  the launch questions and, at most 2 seconds, for the update check.
  `OPERANDI_TIPS=0` keeps it away for scripts. Tests: `tips_window/tests.rs`.
- Not hand-checked on a Mac or Windows.
