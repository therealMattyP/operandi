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
- `tool_form.rs`: data-driven Tool Properties (the field lists).
- `form/command_form.rs`, `toolbox_form.rs`, `toolbox.rs`: toolbox tabs
  drawn from `assets/forms/*.json`; `toolbox_rhythm.rs`: an Open form's
  row gaps, groups, dividers and section headers (TBH-05..07).
- `panel_registry.rs`, `panels.rs`, `panel_docking.rs`, `panel_dot.rs`,
  `panel_close.rs`, `panel_popover.rs`, `panel_maximize.rs`: panels.
- `workspace.rs`, `views.rs`, `floating.rs`, `floating_level.rs`,
  `window_state.rs`: the main window and its views.
- `layouts_edit.rs`, `layout_keys.rs`, `palettes.rs`, `workbench.rs`,
  `window_pie.rs`: layouts stages 2-7; `zone_toggles.rs`: the top bar's
  buttons for the Left, Lower and Right Viewport (#809).
- `form_editor.rs`, `form_editor_pie.rs`, `form_icons.rs`: the Form Editor.
- `toolbar_mode.rs`, `toolbar_collapsed.rs`: the three-mode tool bar.
  `toolbox_flick.rs`: the tool list's drag and flick scrolling;
  `toolbar_scroll_bars.rs`: the opt-in Tool Bar Scroll Bars preference.
  `tool_tab_order.rs` handles tab drags and the saved order for each tool set.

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
