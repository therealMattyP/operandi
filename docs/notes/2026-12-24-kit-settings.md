## What's new

- **Kits can remember settings** between sessions. Removing a kit forgets
  them, or keeps them for a later install if you tick Keep Its Settings.

## Build log

- Kit platform design step 2, section 2.4: `operandi.settings`
  (`operandi-core/src/kits/kit_settings.rs`). The file is
  `kit-settings/<kit id>.json` beside the Kits folder; the design put it
  inside, where a kit named `settings` would clash with it. Panel values
  stay in `kit-panels.json`, which landed first.
- `operandi.kit.remove` takes `keepSettings:true`.
- The kit guide's pages on Python, recipes and commands now say what
  command answers, `operandi.selection` and kept values do.
- Not built yet: `[[setting]]` rows with a Preferences page, and data kept
  with the scene.
