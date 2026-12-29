## What's new

- **Help > Star Us on GitHub**, and a small link in the **Tips** window, open
  Operandi's page on GitHub, where a star helps other people find it.

## Build log

- Star link (UIC-334, branch star-on-github, Jason 2026-12-26):
  `operandi.help.starOnGitHub` in `menus/help_menu.rs`; the link is `star_link`
  in `tips_window/ui.rs`. No star count, no reminder. Tests:
  `star_us_opens_the_project_page`,
  `star_us_opens_the_project_page_and_the_window_stays`.
- Not hand-checked on a Mac or Windows.
