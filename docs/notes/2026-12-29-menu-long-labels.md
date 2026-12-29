## What's new

- **Menus**: menu items renamed in the Form Editor no longer wrap onto a second line. The menu, or sub-menu, widens to fit its longest name.

## Build log

- Reported by a Japanese user, who renamed the menus in the Form Editor: the System menu's entries broke onto two lines. egui remembers a menu's size while the app runs, so names made longer after the menu had been open wrapped inside the old width. `app_menu.rs` `draw_menu_entries` no longer wraps, which also covers sub-menus and the right-click menus drawn from forms (UIC-10, branch menu-long-labels). Tests: `menu_width_tests.rs` (both failed before). The Mac's own menu bar was never affected.
