## What's new

- **A kit can have its own page in Preferences**, under **Kits**. It is
  there while the kit is on, and **Reset Panel** puts it back to the kit's
  defaults.

## Build log

- Kit platform design step 2, section 2.4: `[[setting]]` rows in `kit.toml`
  (API 2 to 4). Core `kits/kit_setting_rows.rs` holds the rows, their
  checks and how a value is kept (in the settings file of
  `operandi.settings`); app `kits/kit_setting_page.rs` draws the page with
  the shared form (UIC-125) and runs `pref.value kit.<id>.<key>` for each
  edit (UIC-165). `sync_kit_ui` adds and removes the pages.
- Beyond the design's list of fields: `file` rows with Browse…, and `hint`,
  as every row needs a tooltip (UIC-119).
- The list of pages scrolls only while a kit has a page.
- Tests: `kit_setting_rows.rs`, `kit_setting_page_tests.rs`, and in
  `operandi-python` `a_kits_rows_answer_their_defaults_to_its_code`. Not
  hand-checked.
- Not built yet: the `settings_changed` event, and defaults where no app
  has registered the kit's rows (the headless bridge).
