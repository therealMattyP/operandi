# `window_layout/`: panels, docking, forms and the workbench (app)

The largest app area: how the window is put together. Panels and the
panel registry, docking and floating windows, layouts editing, palettes,
the toolbox and tool bar modes, the shared form component (every
property panel and dialog), Tool Properties as data, the Form Editor,
workbenches, per-layout keys, viewport zones and the Windows pie.

## Start here

- `form/`: **the shared form component** (UIC-80..125). `form/mod.rs`
  explains it: a command or panel lists its rows, and the component lays
  them out as a dialog (`dialog.rs`) or a panel (`panel.rs`). Most UI
  work ends up here.
- `form/find_rows.rs`: the search in Properties and Preferences (UIC-335).
  Every page draws unseen and the rows that match move into the results, so
  a row drawn with `rows` or `panel` is found without doing anything. A row
  laid out by hand is found when it starts with `option_row::label`; one with
  no label names its button with `option_row::no_label`.
- `tool_form.rs`: data-driven Tool Properties (the field lists).
- `nested_buttons.rs`: what a stacked button turns into while Option is held
- `form/command_form.rs`, `toolbox_form.rs`, `toolbox.rs`: toolbox tabs
  drawn from `assets/forms/*.json`; `toolbox_rhythm.rs`: an Open form's
  row gaps, groups, dividers and section headers (TBH-05..07).
- `find_window/`: Find (Cmd+F, UIC-333), one search for commands, items and
  Shader Tree rows. `mod.rs` says which file does what.
- `tips_window/`: the Tips window at launch and from Help > Tips, and the
  Tips panel (UIC-334).
  The tips are files: [assets/tips](../../assets/tips/README.md).
- `panel_registry.rs`, `panels.rs`, `panel_docking.rs`, `panel_dot.rs`,
  `panel_close.rs`, `panel_popover.rs`, `popover_size.rs`, `popover_offset.rs`, `toolbox_columns.rs` (buttons side by side in a wide one), `tool_set_popover.rs` (F2, F3, F4), `panel_maximize.rs`,
  `panel_tab_keys.rs`: panels. `kit_panel_tab.rs`: a kit's panel as a
  docked tab.
- `workspace.rs`, `views.rs`, `floating.rs`, `floating_level.rs`,
  `window_state.rs`: the main window and its views.
- `center_bar.rs`: the line of tool instructions under the views (UIC-05).
- `layouts_edit.rs`, `layout_keys.rs`, `palettes.rs`, `workbench.rs`,
  `window_pie.rs`: layouts stages 2-7; `zone_toggles.rs`: the top bar's
  buttons for the Left, Lower and Right Viewport (#809).
- `form_editor.rs` (top bar, commands), `form_editor_library.rs` (left),
  `form_editor_canvas.rs` (middle: the form drawn and edited),
  `form_editor_inspector.rs` (right), `form_editor_pie.rs`, `form_icons.rs`:
  the Form Editor (UIC-213).
- `toolbar_mode.rs`, `toolbar_collapsed.rs`: the three-mode tool bar.
  `floating_props.rs`: when the floating Tool Properties panel (Mini
  Properties, Space) shows.
  `toolbox_flick.rs`: the tool list's drag and flick scrolling;
  `toolbar_scroll_bars.rs`: the opt-in Tool Bar Scroll Bars preference.
  `tool_tab_order.rs` handles tab drags and the saved order for each tool set.

- `option_popovers.rs`: the mode bar's pinnable option panels (Symmetry and
  Work Plane) in the Snapping popover's frame: opening, closing, the pin and
  the saved place. `symmetry_popover.rs` and `work_plane_popover.rs` hold
  their rows.
- `mode_bar_overflow.rs`: the mode bar's parts and its » menu;
  `mode_bar_kits.rs`: the slot kits add buttons to.

## Testing

23 `*_tests.rs` files here. `scripts/check-fast.sh form` or `... layout`.

## Gotchas

- UI layout code never owns modelling data.
- Form JSON in `assets/forms` is in the order users see. Never sort it.
- Every panel and dialog follows the UI bible
  ([UI_BIBLE.md](../../../../docs/UI_BIBLE.md)); cite the UIC rule you
  follow or break.

## See also

[WORKSPACE_LAYOUT.md](../../../../docs/WORKSPACE_LAYOUT.md).
