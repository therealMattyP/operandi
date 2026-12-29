## What's new

- A text field in a menu of a kit's view can be edited with the mouse.
  Before, clicking into it closed the menu.

## Build log

- Kit stack menus close on a click outside, not on every click (#2858).
  `kits/kit_stack.rs` `menu_config`, `right_click_menu` (which also hands
  the rule to submenus). A command still closes its menu. Tests:
  `kits/kit_stack_menu_tests.rs`. Not hand-checked.
