# `controls/`: shared controls and looks (app)

The widgets every panel shares: number fields (scrub, detents, Tab
between fields, min/max labels), the colour field and Colour Picker, the
tree list, popup title bars, icons (rendered and flat), greyed-control
reasons, user-facing text rules, typography and branding.

## Start here

- `tree_list.rs`: the one shared tree list (Items, Shader Tree, ...; UI
  bible section 10).
- `colour_field.rs`, `colour_picker.rs`, `os_color.rs`,
  `os_color_place.rs`, `value_display.rs`:
  every colour in Operandi goes through the colour field.
- `scrub.rs`, `detents.rs`, `numeric_tab.rs`, `range_labels.rs`: number
  fields.
- `icons.rs`: the `Icon` enum and the icon table. `rendered_icons.rs`
  picks Icon Studio artwork by role, control size and display density. `icon_packs.rs`: user icon packs
  (a folder of SVG/PNG files by icon name) drawn before the built-in art.
- `dropdown.rs`: every drop-down list (`ComboBox`, use it instead of the
  toolkit's): press opens it, slide and let go picks (UIC-88).
- `unavailable.rs`: greyed controls explain why when hovered.
- `ui_text.rs`: keeps internal spec codes out of text users see.
- `popup_title.rs`, `collapse_line.rs`, `typography.rs`, `branding.rs`,
  `log_ring.rs`, `original_compatible.rs`, `os_mouse.rs`.

## Testing

`tree_list_tests.rs`, `number_field_tests.rs`, `numeric_tab_tests.rs`,
`scrub_tests.rs`, `dropdown_tests.rs`.

## Gotchas

- Read the UI bible ([UI_BIBLE.md](../../../../docs/UI_BIBLE.md)) before
  changing any control. Cite UIC rule numbers; departures need the
  maintainer's OK.
- New icons come only from the icon studio (AGENTS.md "Icons"). Any other
  icon is a placeholder and must be called one in the pull request.
- The icon table in `icons.rs` is *not* sorted yet; add your line in its
  section without reordering.
- Drop-downs: `dropdown_tests.rs` fails if any code uses the toolkit's
  combo box directly; its release-to-pick is replayed as a click from the
  app's raw-input hook (and the test `draw` helper).
- User-facing text never shows spec codes (TK-12, UIC-51 ...).
