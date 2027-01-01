# `kits/`: optional add-ons (core)

Kits are add-ons installed into the user's Kits folder and turned on in
Kit Manager. This area reads the `kit.toml` manifest, installs kits, and
runs what they add: importers (kit API 1), commands and Mesh Stack ops
(kit API 2), and outside renderers (kit API 3). Kits run as helper
programs in their own process; Operandi never loads their code.

The app side (commands, Kit Manager, Kits menu, panels) is in
[`operandi-app/src/kits/`](../../../operandi-app/src/kits/README.md).

## Start here

- `kit_manifest.rs`: parsing and checking `kit.toml`.
- `kit_folder.rs`: finding installed kits, on/off state, installing from a
  zip or folder.
- `kit_import.rs` (+ `kit_progress.rs`, `kit_structure.rs`): importers and
  helper protocol 1.
- `command_query.rs`: the commands there are, kits' ones included, as JSON.
- `kit_command_needs.rs`: what a command needs before it can run.
- `kit_commands.rs`, `kit_meshop.rs`, `kit_panel.rs`, `kit_fields.rs`:
  kit API 2 (commands, mesh ops, panels and their values).
- `kit_settings.rs`, `kit_setting_rows.rs`: what a kit keeps between
  sessions, and the `[[setting]]` rows of its Preferences page.
- `kit_interface.rs`, `kit_properties.rs`: what a kit adds to Operandi's
  own menus and bars (`[[form]]`, `[[keymap]]`) and to Properties
  (`[[properties]]`).
- `kit_material_map.rs`: Material Ref fields stored per exact tag in a renderer setting.
- `kit_get/updates.rs`: match an installed renderer kit to a newer GitHub package.
- `kit_render.rs`, `renderer_channels.rs` (settings as channels), `render_snapshot.rs` ("ORS"), `kit_live.rs`,
  `live_delta.rs`, `render_renderer.rs`: kit renderers and helper
  protocol 2.
- `kit_partial.rs`: an installed kit with a mistake in a command, panel or
  other interface part, read without that part.
- `kit_settings.rs`: what a kit keeps between sessions (what it keeps in
  the scene is `scene_items/kit_scene_data.rs`).
- `kit_selection_op.rs`: `[[selection_op]]`, a kit's rule for a Mesh Stack
  step's Selection. A row holds a `KitPick` (`SelKind::Kit`), which keeps
  its values with the kit off, and the last answers per mesh, so drawing
  never waits for the kit.
- `kit_tool_decl.rs`, `kit_tools.rs`, `kit_tool_background.rs`: `[[tool]]`,
  a modeling tool from a kit. Its live preview is
  `editor/preview_kit.rs`; the kit's process is asked by
  `operandi-kit-host`.
- `kit_tool_events.rs`: a `[[tool]]` with `events`, which hears presses,
  drags and keys: its plan, its state and the events that wait. The live
  tool is `editor/kit_event_tool.rs`, the command `tool.event` is
  `commands/kit_event_command.rs`, the pointer the app's
  `viewport/kit_event_tool.rs`.
- `kit_falloff_decl.rs`, `kit_falloffs.rs`, `kit_falloff_weights.rs`,
  `kit_falloff_handles.rs`: `[[falloff]]`, a falloff from a kit: what the
  manifest says, the table `Falloff::Kit` points into, the one call that
  weighs a mesh (and its memory), and the handles. Under a live tool:
  `editor/preview_falloff.rs`; on Mesh Stack operations:
  `meshops/meshop_kit_falloff.rs`; typed lines:
  `commands/kit_falloff_line.rs`.
- `kit_reference.rs`: reading reference-style kit folders and printing a
  port report (`operandi.kit.check`).

## Testing

`tests/kits.rs`, `kit_commands.rs`, `kit_packages.rs`, `kit_partial.rs`, `kit_reference.rs`,
`kit_renderers.rs`, `kit_live.rs`, `kit_reach.rs`, `kit_tools.rs`,
`kit_event_tools.rs`, `kit_falloffs.rs`, `kit_falloffs_stack.rs`,
`kit_selection_steps.rs`, `taz_kits.rs`.

## Gotchas

- The protocols are versioned contracts with outside programs. Additions
  must keep older helpers working (see how `kit_progress.rs` is an
  optional addition to protocol 1).
- Foundry's own kits stay off-limits. A third-party kit's code may be
  reused only when its licence is GPL-compatible or its author brings it.

## See also

[KITS.md](../../../../docs/KITS.md) (the contract) and the user guide's
`kits/` pages.

`kit_manifest.rs` reads API 1–3 manifests, and the tables an API 4 manifest
shares with them (`KitManifest::with_parts`), with one set of checks. The
tables only a worker needs are read in `kit_contract.rs` (`[kit]`
capabilities, `[[meshop]]`) and `kit_worker_package.rs` (the rest).

API 4 package validation, dependency locks and private staging live in
`kit_worker_package.rs`. The loaders register an API 4 kit's shared tables
while its files are approved (`KitState::approved`, `KitState::is_on`), and
never its worker callbacks. A `[[command]]` with a `callback` registers like
any other; the app runs it in the worker (`kits/kit_command_run.rs`).

`kit_draw_check.rs` checks API 4 draw lists for tools, widgets and kit
item drawings, each with its own profile (spaces, handles, byte budget).

`kit_meshop_bulk.rs`
owns the API 4 position batch, validation and registration lifetime. Its
runners (positions, whole mesh) are supplied by the binding for the enabled
worker.

`mesh_packet.rs` writes a mesh with all its maps, a step's selection,
falloff and linked items as one packet; `mesh_packet/reply.rs` puts a kit's
packet back onto the mesh it was made from (keep, replace, remove). Every
way a kit gets a whole mesh goes through these two: `effect = "mesh"`,
`data = "full"`, and `mesh_packet/item.rs` for `operandi.mesh_read` and
`mesh_write`. A new vertex map kind needs a stream in
`operandi-kit-api/src/mesh_packet.rs`, both files here and
`operandi_mesh.py`; until it has one it is carried but kits don't see it.
