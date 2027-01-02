## What's new

- Selected vertices, edges and polygons are now the same orange in every
  color scheme, **Steel** included. Buttons that are on keep each scheme's
  own accent color. You can still pick another **Selection** color under
  **Preferences > Display > Colors**, and one you picked before stays.

## Build log

- Selection is #F59E20 in every built-in scheme and no longer follows Accent
  (UIC-337, branch selection-orange-every-scheme). `theme.rs`
  `viewport::SELECTION`; no scheme in `theme/presets.rs` sets it. Files saved
  while schemes pinned their own selection colour drop it on load
  (`settings/color_theme.rs` `drop_scheme_selection`). Tests:
  `selection_is_one_orange_in_every_scheme`,
  `old_scheme_selections_turn_orange_and_picked_ones_stay`. The active-handle
  and Symmetry Selection colours are their own swatches and didn't change.
  Not hand-checked on a Mac.
