## What's new

- **Show Me Where** in Find points at a command's button: it opens the right tab, scrolls to the button and draws a ring around it, without running it. Press Shift+Enter on a command.
- **Show Me Where** in a lesson points at the button for the step.

## Build log

- UIC-333, UIC-334, branch show-me-where. `window_layout/show_where.rs`; buttons report themselves with `place_of` while they draw. Also a command: `operandi.help.showWhere command:{Bevel}`. Every command Find lists: `every_button_is_found` (ignored, about 4 minutes; `SHOW_WHERE_PART=1/8` runs a part).
