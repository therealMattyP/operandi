## What's new

- A kit's panel docks like Operandi's own: add it with the **+** after a
  panel group's tabs, from the **Window** menu or in a viewport zone, and
  it is saved with your layout.
- Kit panels remember their values when you quit, and a kit panel window
  that was open opens again.

## Build log

- Kit panels are panel kinds (`PanelKind::Kit`, branch
  kit-panels-dock-and-remember; UIC-155..157, 209). `window_layout/
  kit_panel_tab.rs`; layouts save `Kit Panel <kit>.<panel>`. Listed under
  Utilities, since UIC-156 fixes the categories.
- Values are kept in `kit-panels.json` (UIC-73). `kits/kit_panel_memory.rs`,
  core `kit_panel.rs` `kept_values` / `restore`; `remember = false` on a
  `[[panel.field]]` opts out. Open windows wait for their kit
  (`palettes.rs` `waiting`).
- Tests: `kit_panel_tab_tests.rs`, `kit_panel_memory_tests.rs`,
  `panel_values_kept_and_put_back`. Not hand-checked. Kits still have no
  image sequence loader: Operandi has no image sequences yet.
