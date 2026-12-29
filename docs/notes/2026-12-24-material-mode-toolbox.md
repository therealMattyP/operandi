## What's new

- The **Dynamic Toolbox** has its own tools in **Materials** mode: assign a
  material, part or selection set, choose what a click picks by, select,
  hide and show, cut and paste, and the five shape tools that suit a whole
  material. It showed the full polygon set before.
- The Form Editor's **In Mode** setting has a **Materials** button.

## Build log

- Materials toolbox (the maintainer's pick, 2026-12-24, branch
  material-mode-toolbox, on top of items-toolbox-item-mode-only): form
  `toolbox.materials`; `operandi.mode.is` knows `material`. Materials mode
  is Polygons mode with a region click, so `polygon` stays true there and a
  Polygons group gives way only to a neighbour made for Materials
  (`command_form::gives_way`); older custom toolboxes look as before.
- `materials_toolbox_tests.rs` presses every button in Materials mode. Not
  hand-checked.
