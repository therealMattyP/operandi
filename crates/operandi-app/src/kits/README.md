# `kits/`: kits in the app (app)

The `operandi.kit.*` commands, loading kits at start-up, running kit
commands, the install dialog and Kit Manager, the Kits menu and kit
panels, and kit views (a view-area kind a kit adds). The kit contract and
protocols are in core's [`kits/`](../../../operandi-core/src/kits/README.md).

## Start here

- `kit_commands.rs`: `operandi.kit.*` and start-up loading.
- `kit_command_run.rs`: running kit commands.
- `kit_command_state.rs`: greying and lighting a kit's own commands.
- `kit_updates.rs`: opt-in renderer kit checks and download offers in Preferences.
- `kit_manager.rs`: installing `.opkit` packages without typing.
- `kit_ui.rs`: kit menus and panels, described as data.
- `kit_forms.rs`: kits' own forms in Operandi's menus, toolbox and pies
  (`[[form]]`), and the switch that hides them.
- `kit_icons.rs`: checks the pictures kits put on their own buttons.
- `kit_property_ui.rs`: kits' sections in Properties (`[[properties]]`).
- `kit_keys.rs`: kits' own keys (`[[keymap]]`) and their Input Map rows.
- `kit_setting_page.rs`: kits' pages in the Preferences window.
- `kit_view.rs`: kit views.
- `kit_widget.rs`: API 4 widget content, input and lifetimes for both surfaces.
- `kit_item_draw.rs`: asks API 4 workers for kit items' own 3D-view
  drawings, caches them per item and paints or picks them (`view.rs`).
- `kit_worker.rs`: API 4 kits in the app: turning them on and off, their
  tools and widgets (`kit_worker/tool.rs`, `surfaces.rs`), when their
  approval is checked and the developing switch (`approval.rs`). Their
  processes are `operandi-kit-host`'s.
- `kit_tool_commands.rs`: starting a kit's `[[tool]]` and its place in the
  Kits menu. Its previews run from `kit_worker/live_tools.rs`; the panel is
  `tools/kit_tool_form.rs`, the handles `viewport/kit_tool_handles.rs`.
  A tool with `events` gets its clicks from `viewport/kit_event_tool.rs`.
- Falloffs from kits: the menu and Tool Properties are
  `deformers/kit_falloff_panel.rs`, the handles
  `viewport/kit_falloff_view.rs`, Mesh Stack rows
  `items/mesh_stack_kit_falloff_ui.rs`. `kit_worker/live_tools.rs` brings
  the weights in.
- `kit_picture.rs`: keeps a broken kit picture from taking the app down.

## Testing

`kit_commands_tests.rs`, `kit_command_run_tests.rs`,
`kit_manager_tests.rs`, `kit_reference_tests.rs`,
`kit_interface_tests.rs` (forms and keys), `kit_places_tests.rs`
(pictures, mode bar, Properties), `kit_setting_page_tests.rs`.

## Gotchas

- Kits describe forms and the app draws them (KIT-4). API 4 code
  runs in its own process.
- Anything a kit supplies (pictures, text, values) is untrusted input.
  Fail gracefully, never panic.
