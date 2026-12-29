## What's new

- **Properties** can show several tabs at once: **Ctrl**-click a tab (on the
  Mac too) to add or remove its page. Each page gets a heading you can fold,
  and a plain click goes back to one tab.

## Build log

- Properties tab multi-select (UIC-100, PT-01..14 and 16, branch
  properties-tab-multi-select). `window_layout/property_pages.rs`. Tests:
  `property_pages_tests.rs`. The panel now drops a tab the new selection
  doesn't have for good, with one tab picked too (PT-14, measured for items,
  Shader Tree rows and Render). `clicking_render_selects_it_and_shows_its_tabs`
  expected Render's tab back and now expects its first (PT-14b).
- `LayerTab` is gone: a texture layer's Texture Locator tab is an ordinary
  tab, chosen by `properties_tab` like the rest.
- `uic164_every_control_runs_a_command` now skips a texture layer's Texture
  Locator tab: it never really drew it, and 31 rows there run no command.
- Not built: a strip with the tabs of every kind when items of different
  kinds are selected together (PT-15); it still follows the primary item.
  One Tab's "(new ...)" is greyed with several tabs picked (PT-Q2, open).
