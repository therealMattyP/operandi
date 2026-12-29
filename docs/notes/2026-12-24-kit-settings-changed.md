## What's new

- **Kits hear when their settings change.** A kit can ask to be told when
  someone changes one of its settings in Preferences, so it no longer has to
  keep checking.

## Build log

- `operandi.on("settings_changed", fn)`: `keys` lists the kit's own settings
  that have another value now. Only the kit they belong to hears, whether
  the page, `pref.value`, Reset Panel or its own code changed them. Core
  `kit_settings::set`, `kit_setting_rows::set` and `KitSettings::reset` now
  say what changed; `kits/kit_changes.rs` tells the kit. Tests:
  `a_kit_hears_when_its_own_settings_change_and_who_changed_them`,
  `only_the_kit_whose_setting_changed_hears_of_it`.
