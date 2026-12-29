## What's new

- **Mini Properties** (**Space**) is now the floating **Tool Properties**
  panel, with every row of the tool instead of a short list and the tool's
  name at the top. With the tool bar in **Compact** or **Collapsed**, Space
  hides it and brings it back; in **Open** it opens as well as the docked
  panel. With no tool on it shows the item's name and transform. Its
  background lets a little of the view through.
- New option **Auto-Show Tool Properties** (**Preferences > Defaults >
  UI**, on): turn it off and picking a tool in **Compact** or **Collapsed**
  no longer opens the floating panel; Space still does.
- The Cube's **Radius Segments** and **Sharp** are grey until **Radius** is
  above 0, like **Bulge**.

## Build log

- Space runs `attr.formPopover form:MiniProps` as before, which now toggles
  the floating panel (UIC-66, TMB-29; `window_layout/floating_props.rs`).
  The old window is off behind `SEPARATE_WINDOW` in
  `tools/mini_properties.rs` (Channel Haul's panel still uses it);
  `mini_fields.rs` is kept. Closes PF-03-Q01.
- The floating panel now counts as a pop-over over the view, so a field in
  it keeps the keyboard when the mouse moves (`field_handoff.rs`).
- `Field::script_when_greyed`: a script may set a greyed row (Radius
  Segments and Sharp before a Radius). Tests: `floating_props_tests.rs`,
  `cube_rounding_rows_wait_for_a_radius`.
- Not built: Show Corner (`docs/questions/primitives-show-corner.md`). Not
  hand-checked.
