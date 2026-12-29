## What's new

- **Kits** can add a tab or a section to an item's Properties, a section to
  a tool's Properties, and buttons at the end of the **mode bar**. Turning
  the kit off, or **Show in Operandi's panels and menus**, takes them away.
- **Kits** can put their own square pictures on their own buttons.
- A toolbox button with a custom icon file now shows it, as a Workbench
  button already did.

## Build log

- Kit places, part 2 (kit platform design 3.2, 3.4, KP-Q4 and KP-Q5 as
  Jason answered them on 2026-12-24; branch kit-sections, on top of
  #2384 and #2385; UIC-125, UIC-126, UIC-214, UIC-215, UIC-314, UIC-323).
  `[[properties]]`: core `kits/kit_properties.rs`, app
  `kits/kit_property_ui.rs`. Mode bar slot: form `bar.mode`,
  `window_layout/mode_bar_kits.rs`. Pictures: `kits/kit_icons.rs`.
- `item.channel` sets a kit's own fields on an item (`<package>.<field>`),
  which it could only read before.
- Example kit `block_shop` and guide page `kits/forms-and-keys.md` have all
  three. Tests: `kit_places_tests.rs`. Looked at in the running app
  on Linux: tabs, pictures, the bar button and the "»" menu.
- Not built: sections for Mesh Stack operations, materials, the scene and
  the renderer; pictures in menus and in lists that open from a button.
