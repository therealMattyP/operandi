# Operandi kit developer guide

A kit is an optional add-on for Operandi: a folder with a `kit.toml`
manifest and the files it needs. People install it from an `.opkit`
package (double-click, a drop on the window, or System > Install Kit…,
which shows what it adds first) and turn it on themselves; the Kit
Manager (System > Kits…) lists, turns on and off and removes kits. This guide is for kit authors, including contributors
working from a fork with their own AI assistant: everything you need is
here and in `examples/kits/`.

The user guide's page for people installing kits is
[guide/src/scripting/kits.md](guide/src/scripting/kits.md).

## What a kit can do

| Kit API | A kit can | Page |
|---|---|---|
| 1 | add file types to **File > Import**, read by a helper program the kit ships | [Importers](guide/src/kits/importers.md) |
| 2 | add commands made of command lines Operandi already runs | [Kit commands](guide/src/kits/commands.md) |
| 2 | run a Python part: commands, timers, mesh operations, permissions (`[python]`, `[[python.command]]`) | [Kit API 2: a Python part](#kit-api-2-a-python-part) |
| 2 | add entries to a Kits menu, panels with values, buttons and pictures, and views (`[[menu]]`, `[[panel]]`, `[[view]]`) | [Kit menus and panels](guide/src/kits/ui.md), [Kit UI](#kit-ui-menu-and-panel-api-2) |
| 3 | add an outside renderer to the Render item's **Renderer** choice, run by a helper program that reads a render snapshot, or by a command of the kit | [Renderers](guide/src/kits/renderers.md), [The render snapshot](guide/src/kits/ors.md) |
| 3 | add item kinds with their own values, edited in Properties and listed in the scene snapshot (`[[item]]`) | [Item kinds](guide/src/kits/items.md) |
| 3 | add materials to the Shader Tree that their renderer draws, with a stand-in look in Cycles (`[[material]]`) | [Kit materials](guide/src/kits/materials.md) |

The installed-kit loader supports API 1–3 contributions and API 4 worker packages, whose `kit.toml` also takes every API 1–3 table except `[python]`. See [API 4 workers](guide/src/kits/api4-contract.md) for installation, trust, the runnable echo example, and the callback surfaces available in this build.
[Try a headless document edit](guide/src/kits/api4-contract.md#try-a-document-edit) to see how packages are saved.
[Run a channel driver](guide/src/kits/api4-contract.md#run-channel-drivers-in-the-schematic) to wire two typed outputs in the Schematic.
Run the first viewport proof from the [recorded viewport tool guide](guide/src/kits/api4-viewport.md).
The [Loom widget test](guide/src/kits/api4-viewport.md#the-widget-test) exercises host-drawn API 4 input through the panel and view renderers.

A kit that needs something from a later Operandi release without a new
kit API (a command, a panel feature) says so with `min_operandi = "0.2.0"`
in `[kit]`; an older Operandi refuses it with "needs Operandi 0.2.0 or
newer", and the install dialog shows "Works with Operandi 0.2.0 or newer"
([kit.toml reference](guide/src/kits/manifest.md#which-operandi-min_operandi)).

## Mistakes in kit.toml

The manifest is strict: a mistake is reported, never ignored. For an
**installed** kit, a mistake in a `[[command]]`, `[[python.command]]`,
`[[menu]]`, `[[panel]]`, `[[view]]`, `[[properties]]`, `[[form]]` or
`[[keymap]]` row leaves out that row, whole, and lists it as a problem
(`kits/kit_partial.rs`). What runs a left-out command goes with it: menu
entries, keys, buttons, and `[[command]]`s with it among their lines. A
mistake anywhere else stops the kit, and so does a kit that needs a newer
API or Operandi. Installing and packing refuse any mistake.

## Kit reach

Every kind of thing Operandi has, and whether a kit can add one. When a
change adds a new kind of thing (a new list of tools, operations, file
types, nodes ...), add its row here and in
`crates/operandi-core/tests/kit_reach.rs`: that test fails when the two
disagree, when `kit.toml` gains a table that isn't a Yes row, or when a
row's code has moved. Everything a kit can't add, it can still *drive*
when it has a command: kit commands and Python run any command line.

| Kind of thing | Kits can add it | kit.toml | Code |
|---|---|---|---|
| File importers | Yes | `[[importer]]` | `kits/kit_import.rs` |
| Commands made of command lines | Yes | `[[command]]` | `kits/kit_commands.rs` |
| Commands that run a function of an API 4 worker (`callback`) | Yes | `[[command]]` | `kits/kit_commands.rs`, app `kits/kit_command_run.rs` |
| A Python part: commands and timers | Yes | `[python]` | `kits/kit_manifest.rs` |
| Mesh operations | Yes | `[[meshop]]` | `meshops/meshop_types.rs` |
| Selection rules for Mesh Stack steps | Yes | `[[selection_op]]` | `kits/kit_selection_op.rs` |
| Entries in the Kits menu | Yes | `[[menu]]` | `kits/kit_manifest.rs` |
| Panels | Yes | `[[panel]]` | `kits/kit_manifest.rs` |
| Views | Yes | `[[view]]` | `kits/kit_manifest.rs` |
| Update source for a renderer kit | Yes | `[kit]` | [`update_repo`](guide/src/kits/packaging.md#renderer-kit-updates) in `kits/kit_manifest.rs` |
| Outside renderers | Yes | `[[renderer]]` | `kits/kit_render.rs` |
| Hydra render-delegate plug-ins | Yes | `[hydra]` | `kits/kit_hydra.rs` |
| Item kinds | Yes | `[[item]]` | `kits/kit_items.rs` |
| Shader Tree materials | Yes | `[[material]]` | `kits/kit_materials.rs` |
| Shading Models of the Material | Yes | `[[material]]` | `materials/shading_panel/kit_shading.rs` |
| Material board nodes and port types | Yes | `[[material]]` | `nodes/kit_links.rs` |
| Worker runtimes | Yes | `[runtime]` | `kits/kit_worker_package.rs` |
| Channel drivers and Schematic channel modifiers | Yes | `[[channel_driver]]` | `kits/kit_driver_package.rs` |
| API 4 workers calling Operandi (`start`, `stop`, `post`, `every`) | Yes | - | `operandi-kit-host/src/jobs.rs`, `operandi-python/src/kit_worker/jobs.rs` |
| API 4 worker callbacks | Planned | - | `kits/kit_contract.rs` |
| File exporters | Planned | - | `interchange/mod.rs` |
| Entries in Operandi's own menus, pies and toolbars | Yes | `[[form]]` | app `kits/kit_forms.rs` |
| Buttons at the end of the mode bar | Yes | `[[form]]` | app `window_layout/mode_bar_kits.rs` |
| Sections in item, tool and native Material Properties | Yes | `[[properties]]` | `kits/kit_properties.rs`, app `kits/kit_property_ui.rs` |
| Pictures on the kit's own buttons and tools (`iconFile`, `icon`) | Yes | - | app `kits/kit_icons.rs` |
| Key bindings | Yes | `[[keymap]]` | app `kits/kit_keys.rs` |
| Preferences of its own | Yes | `[[setting]]` | `kits/kit_setting_rows.rs`, app `kits/kit_setting_page.rs` |
| Modeling tools: a function with values, drags and handles | Yes | `[[tool]]` | `kits/kit_tools.rs`, `kits/kit_tool_decl.rs`, app `tools/kit_tool_form.rs`, `viewport/kit_tool_handles.rs`; in C, C++ or Rust (API 4.1, experimental): `operandi-kit-worker/src/native/mesh.rs`, for Rust kits `crates/operandi-kit` |
| Tools that react to clicks, drags and keys | Yes | `[[tool]]` | `kits/kit_tool_events.rs`, `editor/kit_event_tool.rs`, app `viewport/kit_event_tool.rs` |
| One recorded viewport tool per API 4 kit | Yes | `[interaction]` | app `viewport/kit_tool.rs` |
| Falloff kinds | Yes | `[[falloff]]` | `kits/kit_falloffs.rs`, `kits/kit_falloff_weights.rs`, `meshops/meshop_kit_falloff.rs`, app `deformers/kit_falloff_panel.rs`, `viewport/kit_falloff_view.rs` |
| Other Shader Tree layer kinds | No | - | `materials/shader_tree/layers.rs` |
| Paint inks | No | - | `painting/paint_inks.rs` |
| Sculpt brushes | No | - | `sculpting/sculpt.rs` |
| Bake items | No | - | `render/bake_items/mod.rs` |
| Point operator kinds | No | - | `duplication/point_op.rs` |
| Stored macros | No | - | `commands/macro_file.rs` |

Paths are under `crates/operandi-core/src/` unless they say app
(`crates/operandi-app/src/`).

## Kit sight

What the interface shows, and whether a kit can see it too. Read and
change name an `operandi` function (`selection()`) or a command line;
hear names the `operandi.on` kinds. A `-` is a gap, and the last column
says what is missing. When a change shows new state on screen, add its row
here and in `crates/operandi-core/tests/kit_sight/rows.rs`: `kit_sight.rs`
fails when the two disagree, when a named function, command or event
doesn't exist, when `operandi.on` gains a kind no row names, or when a
row's code has moved. It can't notice new state by itself.

| What you see | Read | Hear | Change | What's missing |
|---|---|---|---|---|
| Component and item selection | `selection()` | `selection_changed` | `select()` | - |
| Selection mode | `selection()` | `mode_changed` | `select()` | - |
| Items in the scene | `items()` | `item_added`, `item_removed`, `scene_loaded` | `create_item()` | - |
| An item's name, visibility, place and settings | `item_get()` | `item_changed` | `set_channel()` | - |
| Item groups and the picked one | `item_groups()` | `item_groups_changed` | `operandi.itemGroup.add` | Nothing sets the picked one: it is the window's own. |
| Meshes, vertex maps and polygon tags | `mesh_read()` | `item_changed` | `mesh_write()` | - |
| Current weight map | `vertex_maps()` | `vertex_maps_changed` | `select.vertexMap` | - |
| Current UV map | `vertex_maps()` | `vertex_maps_changed` | `operandi.uvMap.select` | - |
| Current morph and colour maps | `vertex_maps()` | `vertex_maps_changed` | `select.vertexMap` | - |
| Shader Tree layers and materials | `shader_tree_get()` | `material_changed` | `shader_layer_set()` | - |
| Images | `image.list` | - | `operandi.clip.rename` | No event. Which image is picked in the Images panel can't be read. |
| Shader Tree's selected layer | `shader_selection()` | `shader_selection_changed` | - | The window owns selection. `operandi.render.showItem` selects the Render item; no setter for the layers. A Material button can request `material_context` at click time for the displayed layer, group and tag. |
| Renderer kit fields on Material Ref | `operandi.render.rendererSetting` | - | `operandi.render.rendererSetting` | No event. Read or replace the map for the active renderer. |
| Render output settings | `render_outputs_get()` | `material_changed` | `render_output_set()` | - |
| Open tool | `tool()` | `tool_changed` | `tool.set` | - |
| Open tool's values | `tool()` | `tool_values` | `tool.attr` | - |
| Action Center | `action_center()` | `action_center_changed` | `Action Center` | - |
| Work plane | `work_plane()` | `work_plane_changed` | `operandi.workPlane.edit` | - |
| Work plane bookmarks | - | - | `operandi.workPlane.addBookmark` | No event, and no script function lists them. |
| Symmetry | `symmetry()` | `symmetry_changed` | `symmetry.set` | - |
| Snapping | `snapping()` | `snapping_changed` | `Snapping Toggle` | Only the toggle has a command: targets and ranges can't be set. |
| Falloffs | `falloff_weights()` | `falloff_changed` | `tool.set` | - |
| Current time | `operandi.anim.query` | `time_changed` | `set_time()` | - |
| Playback | `operandi.anim.query` | `playback` | `operandi.time.play` | - |
| Current actor, its active action and pose | `operandi.actor.query` | - | `operandi.action.activate` | No event. The actor itself is picked with operandi.actor.current. |
| The timeline's sound | `operandi.audio.query` | - | `operandi.audio.settings` | No event. Whether its waveform shows can be set (operandi.anim.waveform) but not read. |
| Selected channels and keys | `operandi.anim.query` | `channel_selection_changed` | `operandi.key.select` | - |
| Selected nodes in the Schematic | `node_selection()` | `node_selection_changed` | - | Nothing sets it. Selected wires can't be read. |
| 3D view camera | `views()` | `view_changed` | `viewport.fit` | A script can frame the view but not place or turn its camera. |
| 3D view shading and display options | `views()` | `view_changed` | `view3d.shadingStyle` | Only the shading style's name is read and heard: none of the display options (MCP view_set sets them). |
| A Camera view's 2D Pan/Zoom | `enabled()` | - | `operandi.view3d.panZoom2d` | No event. Whether it is on can be read, but not how far it is zoomed or where. |
| What is under the pointer | `pick()` | - | - | No event: a kit's own tool gets clicks and hovers, nothing else does. Nothing to change. |
| Whether a command is greyed or lit | `enabled()` | - | `command_state()` | No event: ask again. command_state() sets it for the kit's own commands only. |
| Layout | `layout()` | `layout_changed` | `layout.restore` | - |
| Properties' picked tabs | - | - | - | The window owns the picked tabs, like the panel's layout. `operandi.render.showItem` picks one of the Render item's. |
| Preferences | `pref()` | `preferences_changed` | `pref.value` | - |
| A kit's own settings | `settings.get()` | `settings_changed` | `settings.set()` | - |
| Paint tool and brush settings | `paint()` | `paint_changed` | `operandi.paint.set` | - |
| The Sculpt HUD, shown or hidden | `enabled()` | - | `operandi.sculpt.hud` | No event. |
| Render settings | `render_settings_get()` | `render_settings_changed` | `render_settings_set()` | - |
| Shot list, with each shot's passes and actions | `operandi.shot.exportCsv` | - | `operandi.shot.set` | No event. The list is read as a CSV file; the entered shot can't be read. |
| Render in progress and finished | `render_status()` | `render_started`, `render_finished` | `render` | No event for progress: ask again. The finished picture is read from its file. |
| Renderer kit updates in Preferences | - | - | `operandi.kit.get` | No event or query. Only the user can opt into daily checks or confirm an update. |
| A live renderer's progress in a 3D view | - | - | - | No event. The line in the view shows it, and scripts can't read it. Its on and off is a preference. |
| Undo history | `history()` | `history_changed` | `undo()` | - |
| Macro recorder, on or off | `enabled()` | - | `macro.record` | No event. The recorded lines can't be read; `macro.saveRecorded` writes them to a file. |
| Scene file | `scene_file()` | `scene_loaded`, `scene_saved` | `scene.save` | - |
| Project folders | `project_paths()` | - | `operandi.project.set` | No event. |

Scripts and kits can also do what an MCP client can:
`crates/operandi-mcp/tests/script_parity.rs` fails when a bridge tool has
no `operandi` function and no written reason. Its rows marked `Gap` are
the list of what is still missing.

## The guide

The pages live in the User Guide, so they are published with it at
operandi3d.org/guide/ under **Scripting and the test bridge > Making
kits** ([guide/src/kits/](guide/src/kits/README.md)). The web pages call
Modo "the reference app", as the whole User Guide does.

1. **Six tutorials**, starting with [Your first
   kit](guide/src/kits/first-kit.md). Each shows a kit from
   `examples/kits` word for word: change both together. `kit_guide.rs`
   (core) compares them, and `kit_tutorial_tests.rs` (app) uses each kit
   as its tutorial says.
2. **[kit.toml reference](guide/src/kits/manifest.md)**: every table and field,
   which API brought it, and the checks.
3. **[Importers and helper protocol 1](guide/src/kits/importers.md)**: how
   Operandi runs a helper, output formats, writing and testing helpers.
4. **[Kit commands](guide/src/kits/commands.md)**: arguments, undo, queries, names,
   and the `operandi.kit.*` commands that manage kits.
5. **[Kit menus and panels](guide/src/kits/ui.md)**: `[[menu]]`, `[[panel]]`,
   and reading and setting panel values.
6. **[Packaging, licences and shipping](guide/src/kits/packaging.md)**: the `.opkit` package and the install dialog,
   signing, licences, a checklist before you publish.
7. **[Troubleshooting](guide/src/kits/troubleshooting.md)**: every error message,
   what causes it, how to fix it.
8. **[Porting a Modo kit](guide/src/kits/porting.md)**: `operandi.kit.check` and
   its port report, what works today, porting by hand.
8. **[Renderers and helper protocol 2](guide/src/kits/renderers.md)**: the
   `[[renderer]]` table, protocol 2, cancel, outputs and cheap textures.
9. **[The render snapshot (ORS)](guide/src/kits/ors.md)**: the published
   scene format a renderer reads.

## Examples

| Folder | Shows |
|---|---|
| [`examples/kits/key_light`](../examples/kits/key_light) | Tutorial 1: a command, a menu entry and a panel, no code (API 2). |
| [`examples/kits/line_up`](../examples/kits/line_up) | Tutorial 2: a panel with Python behind it (API 2). |
| [`examples/kits/mesh_toys`](../examples/kits/mesh_toys) | Tutorial 3: two mesh operations (API 2). |
| [`examples/kits/save_reminder`](../examples/kits/save_reminder) | Tutorial 5: start, stop and a timer (API 2). |
| [`examples/kits/spawn_points`](../examples/kits/spawn_points) | Tutorial 6: an item kind and an exporter (API 3). |
| [`examples/kits/tri_import`](../examples/kits/tri_import) | The tutorial's kit: a Python helper importer plus a command (API 2). |
| [`examples/kits/off_import`](../examples/kits/off_import) | An importer with a compiled Rust helper and a `build-kit.sh` (API 1). |
| [`examples/kits/panel_press`](../examples/kits/panel_press) | A modeling tool that is also a Mesh Stack step (API 4). |
| [`examples/kits/stud_placer`](../examples/kits/stud_placer) | A tool that reacts to clicks, drags and a key (API 4). |
| [`examples/kits/box_falloff`](../examples/kits/box_falloff) | A falloff with handles in the view (API 4). |
| [`examples/kits/random_falloff`](../examples/kits/random_falloff) | Yoshiaki Tazaki's RandomFalloff, brought over (API 4, MPL-2.0). |
| [`examples/kits/same_way`](../examples/kits/same_way) | A selection rule for the Mesh Stack, and a tool that selects with a click (API 4). |
| [`examples/kits/command_macro`](../examples/kits/command_macro) | Commands only, no helper (API 2). |
| [`examples/kits/block_shop`](../examples/kits/block_shop) | A toolbox tab, a menu entry, a pie and a key (API 2). |
| [`examples/kits/procedural_volume`](../examples/kits/procedural_volume) | A volume from Python: a noise cloud written with `operandi.write_vdb` and shown by a VDB Volume (API 2). |
| [`examples/kits/snapshot_preview`](../examples/kits/snapshot_preview) | A renderer: a Rust helper that reads the render snapshot and writes EXR (API 3). |
| [`examples/kits/dot_render`](../examples/kits/dot_render) | A renderer that runs a kit command instead of a helper program (API 3). |
| [`kits/hydra`](../kits/hydra) | The bundled Hydra renderer (Storm): a C++ helper on OpenUSD, Apache-2.0, built by `scripts/build-hydra-helper.sh` (API 3). |
| [`fixtures/kits/reference_demo`](../fixtures/kits/reference_demo) | A hand-written Modo-style kit for `operandi.kit.check`. |

## Kit API compatibility checks

`kit_compatibility.rs` installs the checked-in API 1–3 examples, discovers
bundled Hydra and runs the command macro. For a release check, build the
unchanged OFF and Snapshot Preview helpers with the `build-kit.sh` in each
example.
Run `OPERANDI_REQUIRE_KIT_EXAMPLE_HELPERS=1 scripts/test-all.sh kit_compatibility`
after building them.

The test runs helper protocol 1 against the OFF cube, checks that import preserves
selection, and checks the protocol 2 renderer's EXR outputs from an ORS v1
snapshot. The bundled Hydra manifest and registration are checked even on a
build without the optional Hydra helper.

Run `scripts/check-kit-api-native.sh` on each SDK target with a supported
shell, or use the MSVC commands in the [contract guide](guide/src/kits/api4-contract.md#use-the-native-bootstrap).
The native fixture is built from its frozen header and opened by a host
compiled against the current SDK. Existing tests also cover the embedded
Python kit runtime, declarative views, Mesh Stack callbacks, saved kit
items and materials.

## Published kits

A kit whose files don't change must load, register and answer as it did
before. `scripts/kit-compat.sh` checks that: it downloads the published kits
at the commits in `fixtures/kit-corpus/kits.txt`, adds the ones in this
repository, installs and uses each in a test app without a window, and
compares the result with `fixtures/kit-corpus/report.txt`. Cloud CI runs it
on Linux and fails on any difference.

- **It found a difference:** the change breaks somebody's kit. Fix the
  change, not the report. `--save` is for a difference the maintainer asked
  for, a new kit, or a kit moved to a newer commit; say which in the pull
  request.
- **Adding a kit:** one line in `kits.txt`, then `scripts/kit-compat.sh
  --save`. The kit has to be in a public `operandi3d` repository.
- **What it can't see:** what happens once Octane, Plasticity, Arnold or
  3Delight is running (the kits answer "not running" here), helper programs
  such as STEP's, and API 4 kits' own programs, which have tests of their
  own (`kit_manager_tests.rs`, `crates/operandi-app/tests/kit_worker.rs`).

## Where the old sections went

Code comments and older notes point at sections of this file by name.
They now live here:

| Old section | Now |
|---|---|
| Start from the example | [Getting started](guide/src/kits/getting-started.md) |
| The kit folder, Packaging, Licences | [Packaging](guide/src/kits/packaging.md) |
| kit.toml | [kit.toml reference](guide/src/kits/manifest.md) |
| Helper protocol 1, Testing your kit | [Importers](guide/src/kits/importers.md) |
| Kit commands, Names, Commands | [Kit commands](guide/src/kits/commands.md) |
| Reference-style kits | [Porting](guide/src/kits/porting.md) |

## Where it lives in the code

| File | What |
|---|---|
| `crates/operandi-core/src/kits/kit_manifest.rs` | `kit.toml`, `KIT_API_VERSION`, the checks |
| `crates/operandi-core/src/kits/kit_folder.rs` | Finding kits, `kits.toml` (on, and seen), packages (`.opkit`), installing, removing |
| `crates/operandi-core/src/kits/kit_panel.rs` | Kit panels' values (`operandi.kit.panelGet`) |
| `crates/operandi-app/src/kits/kit_panel_memory.rs` | Kit panels' values across restarts (`kit-panels.json`) |
| `crates/operandi-app/src/window_layout/kit_panel_tab.rs` | Kit panels as docked tabs |
| `crates/operandi-core/src/kits/kit_import.rs` | The importer table, helper protocol 1 |
| `crates/operandi-core/src/kits/kit_reference.rs` | Modo-style kits: index.cfg, imports, conditions, `PART_RULES`, the port report |
| `crates/operandi-core/src/kits/kit_commands.rs` | `[[command]]` tables, their checks, the kit command table (one per editor, `Editor::added_commands`), running them headless |
| `crates/operandi-core/src/commands/command_runtime.rs` | `Registry::register_kit` / `unregister_kit`, the API 2 name rule |
| `crates/operandi-core/src/interchange/mod.rs` | `import` hands kit file types to the table |
| `crates/operandi-core/src/kits/kit_render.rs` | The renderer table (built-ins and kits), helper protocol 2 |
| `crates/operandi-core/src/kits/kit_render_job.rs` | Renderers that run a kit command: the job folder, the scene kept for a frame |
| `crates/operandi-core/src/kits/kit_live_command.rs` | The same renderers drawing live: the session folder, its orders and report |
| `crates/operandi-core/src/kits/render_snapshot.rs` | The ORS snapshot format: writer, reader, output names |
| `crates/operandi-core/src/kits/render_renderer.rs` | `operandi.render.renderer`, `renderers`, `snapshot` |
| `crates/operandi-cycles/src/snapshot.rs` | Building a snapshot from the Cycles hand-off's own data (KIT-2) |
| `crates/operandi-cycles/src/kit_renderer.rs`, `kit_outputs.rs` | Running a kit renderer, its pictures back into Render Outputs |
| `crates/operandi-app/src/kits/kit_commands.rs` | `operandi.kit.*`, loading kits at start-up |
| `crates/operandi-app/src/kits/kit_command_run.rs` | Kit commands in the app's registry, running their lines |
| `crates/operandi-app/src/kits/kit_forms.rs`, `kit_keys.rs` | Kits' own forms and keys |
| `crates/operandi-app/src/kits/kit_manager.rs` | The install dialog, the Kit Manager, new kits |
| `crates/operandi-app/src/kits/kit_ui.rs` | The Kits menu, kit panels as palettes |
| `crates/operandi-app/src/kits/kit_view.rs` | Kit views (`[[view]]`) in view areas |
| `crates/operandi-python/` | Kits' Python parts, the `operandi` module |
| `crates/operandi-app/src/graphics/kit_raymarch_gpu.rs` | The ray marched surfaces (`sdf`) of kit item drawings in the 3D view (sphere tracing, half resolution while moving) |
| [operandi-kit-plasticity](https://github.com/operandi3d/operandi-kit-plasticity), [operandi-kit-octane](https://github.com/operandi3d/operandi-kit-octane) | Bridge kits with Python parts, panels and views (API 2), in their own repositories |
| `assets/macos/opkit-document-type.plist` | The `.opkit` file type on macOS |
| `scripts/package-kit.sh` | Packaging |

Tests: `crates/operandi-core/tests/kits.rs` (manifest, folder, importers),
`kit_commands.rs` (commands, and the tutorial kit end to end),
`kit_reference.rs` (Modo-style kits); in the app,
`kit_command_run_tests.rs` runs `command_macro` typed, from a script and
over the MCP bridge; `kit_packages.rs` (core) and `kit_manager_tests.rs`
(app) cover packages, the install dialog, the Kit Manager, menus and
panels. Renderer kits: `kit_renderers.rs` in core (manifest, table,
protocol 2 with stand-in helpers), `snapshot_tests.rs` and the opt-in
`kit_renderer_tests.rs` (the example kit end to end) in operandi-cycles,
`render_kit_tests.rs` in the app.

## Rules that don't change (KIT-1..KIT-4, approved 2026-11-17)

- **KIT-1**: each new kind of thing (file formats, items, MeshOps, panels,
  render outputs) comes from one table that built-ins and kits share, and
  an unknown kind loads, shows as missing and saves back unchanged.
- **KIT-2**: renderers, the viewport and bridges read one evaluated scene.
- **KIT-3**: outside renderers connect only through a published protocol,
  in their own process.
- **KIT-4**: kits don't draw their own UI pixels; they describe forms.

Scene files never carry runnable code (D5).

## Kit API 2: a Python part

`api_version = 2` lets a kit carry Python that Operandi runs while the
kit is on. Operandi's macOS, Windows and Linux packages include the
interpreter. Any native Python dependencies a kit ships must support the
platform, architecture and bundled CPython version.

```toml
[kit]
id = "plasticity_link"
api_version = 2
...

[python]
path = "python"            # default; holds the module named like the id

[permissions]              # shown when the kit is turned on
network = ["localhost:8980"]
folders = ["{cache}/OctaneRender/bridge"]

[[python.command]]         # plasticity_link.liveLink on:true
name = "liveLink"
label = "Live Link"
description = "Streams every change made in Plasticity."
args = ["on"]

[[meshop]]                 # type id plasticity_link.cable.item
name = "cable"
label = "Cable"
folder = "Create"          # Add Operator folder (default Kits)
function = "cable"         # default: the name
selection = false          # a Selection input (polygons)
time = false               # the result depends on the scene time

[[meshop.field]]
key = "radius"
label = "Radius"
kind = "distance"          # distance angle percent number count choice
default = 0.01             #   check text item items
```

**Starting.** When the kit is turned on (or Operandi starts with it on),
Operandi puts `<kit>/<path>` on `sys.path`, imports the module named like
the kit's id and calls its `start(kit)` (`kit.id`, `kit.name`,
`kit.folder`). Turning it off calls `stop()` and ends its timers.
`operandi.kit.reload` and `operandi.kit.install replace:true` start it
again, with every module of its package read anew.

**Commands.** Each `[[python.command]]` is the line `<id>.<name> arg:value...`
(typed, or `operandi.run` from a script, where it runs once the script ends). It calls
the module's function of that name with the arguments as text, on
Operandi's turn, as one undo step named "<kit name> <label>". Unknown
arguments are refused before anything runs. What the function returns is
dropped, unless the command says `answers = true`: then a script's
`operandi.run("<id>.<name>")` calls it at once, inside that script's undo
step, and gets the value back (plain data: text, numbers, `True`/`False`,
`None`, lists, dicts), an error comes back as `CommandError`, and a typed
line shows the answer on the status line. (`[[command]]` tables are the
command-line commands above; a kit may have both, as long as the names
differ.)

`effect = "query"` marks a command that only answers: it answers like
`answers = true`, also to `operandi.query`, adds no undo step, and every
change its function tries is refused (`operandi-python/src/queries.rs`).

**Grey and lit buttons.** `needs = { modes = ["edge"], selection = 1,
item_kinds = ["mesh"] }`, on a `[[python.command]]` or a `[[command]]`, is
checked from the scene alone (`kit_command_needs.rs`).
`operandi.command_state(name, enabled=, reason=, lit=)` is the kit's own
word, kept until its program stops (`kit_command_state.rs`). Both grey the
kit's buttons and menu entries (UIC-223), and refuse the command from a
key, a typed line or a script with the same reason. A kit that uses neither
sees no change, and buttons that run Operandi's own commands stay as they
were.

**Jobs: the kit's own threads.** A kit may run threads (a socket, a
watcher). Only Operandi's turn may call Operandi, so a thread hands work
over:

```python
operandi.post(fn, "Plasticity Live Link", kit="plasticity_link")
t = operandi.every(0.1, tick, "Octane Sync", kit="octane_bridge")
t.stop()
```

`post` runs `fn()` when no script runs, as its own undo step with that
label, so the person's own steps in between stay theirs. `every` posts
`fn` every so many seconds (at least 0.05), skipping a tick while the last
one still waits. A tick that waits 5 s (or ten intervals, if longer) is handed
over again, so a job the app never ran doesn't stop the timer. Inside the kit's own functions `kit=` can be left out.
What its threads print goes to the Script Console.

**What is selected.** `operandi.selection()` (the query
`operandi.selection.query [item:<id>]`) answers the mode, the active and
selected items, and every active mesh's vertices, edges and polygons.
Components picked on a Mesh Stack's result come in `on_stack`, because
their numbers are that result's.

**The tool and its settings.** `operandi.tool()` answers the open tool's
name, values and falloffs, or None. `action_center()`, `work_plane()` and
`symmetry()` answer those settings; the Action Center comes with the
centre and axes it gives on this selection, one group per piece under
Local. `falloff_weights(item)` answers a weight per point, so a command
can respect the falloff as the tools do.
`raycast(origin, direction, near, far, items)` answers the nearest visible
polygon a world ray crosses (meshes as modelled, not a Mesh Stack's
result). Each is also a query: `operandi.tool.query`,
`operandi.actionCenter.query`, `operandi.workPlane.query`,
`operandi.symmetry.query`, `operandi.falloff.weights` and
`operandi.scene.raycast`.

**The commands.** `operandi.commands(filter=)` lists the command names and
`operandi.command_help(name)` answers one command's arguments, help and
class (the query `operandi.command.query [name:] [filter:]`). A kit's
`[[command]]` ones are in it; its `[[python.command]]` ones are not.

**Item tags.** Kits find their items by tags, which save with the scene
and follow undo: `item.channel item:<id> name:tag:PLID value:11` (an empty
value removes it; `value:?` reads it) and the query
`operandi.item.list [tag:<type>] [value:<v>]` (id, name, kind, parent,
visible, tags). In Python: `operandi.items(tag=, value=)`,
`operandi.tag(item, kind)`, `operandi.set_tag(item, kind, value)`.

**Polygon groups.** A bridge can keep which source face each polygon is
in an item tag (`put_items` weld `groups_tag`, runs `group:count`), and
`operandi.groups.select`, `.borders`, `.parts` and `.sets tag:<type>`
work with whole faces: grow the polygon selection to them, select the
edges between them, a Part tag or a selection set per face
(`polygon_groups.rs`). A mesh whose polygon count changed since is
refused.

**Mesh operations.** Each `[[meshop]]` is an op type in the same table as
the built-ins (KIT-1): Add Operator lists it, Properties shows its fields,
it saves its values, links items through `item`/`items` fields and runs
again when its input, values, links or (with `time`) the scene time
change. It is computed by the module's function:

```python
def cable(mesh, values, time):
    # mesh: {"points": [(x, y, z)], "polygons": [[i, ...]],
    #        "selection": [polygon, ...] or None,
    #        "links": [{"item", "name", "points", "polygons"}]}  (item space)
    # values: the fields by key; time: seconds
    return {"points": [...], "polygons": [...]}
```

With `data = "full"`, `mesh` is an `operandi.Mesh` instead: every map,
material, part, polygon kind and edge weight, the falloff per point, and
the linked items whole. The function changes it, or returns a mesh; what it
leaves alone stays. Without the key an op works exactly as above. An API 4
op says `callback` and `effect = "mesh"` and gets `(mesh, values,
context)`. Both, and `operandi.mesh_read`/`mesh_write`, use one packet:
`operandi-kit-api/src/mesh_packet.rs` (bytes), core `kits/mesh_packet.rs`
(a `Mesh` to a packet) and `kits/mesh_packet/reply.rs` (a kit's packet back
onto its input), `operandi-python/src/operandi_mesh.py` (Python),
`operandi-kit-api/include/operandi_mesh_packet.h` (C and C++, for
`op_mesh_evaluate_<name>` in a native library; the worker side is
`operandi-kit-worker/src/native/mesh.rs`). Guides:
[Whole meshes](guide/src/kits/mesh-packet.md),
[Tools in C or C++](guide/src/kits/native-tools.md),
[Tools in Rust](guide/src/kits/rust-tools.md). `crates/operandi-kit` is the
Rust library over the same C interface (safe `Call`, `Mesh` and `Edit`, and
`export!`, which writes the exported functions); it depends only on
`operandi-kit-api` without its `wire` feature, so a kit builds with no
other crate. The native part
(API 4.1) is experimental: it may change until it is declared stable, and
kit makers should expect to build again. A kit hands over the
`OP_MESH_EVALUATE_REVISION` it was built for in `op_kit_open`, and one
built for another revision is turned down in words before any of its
functions is called (`Evaluators::same_revision`). The outside review of
the header is still to come.

The function must be pure: it gets data and returns data, and must not
call Operandi (evaluation runs in the background and at any time). A
failure makes the op pass its input through with the message, as any op
does. A scene with the op opens without the kit: the op loads as a
placeholder that keeps its values and runs once the kit is on.

**Falloffs** (API 4). A `[[falloff]]` names a worker function,
`weights(mesh, values, context)`, that answers one number a point, in the
order of the points: 0 to 1, or -1 to 1 with `signed = true`. It gets the
whole mesh packet with the points in the falloff's own space (`space =
"item"`, `"world"` or `"none"`), is called once per mesh, selection and set
of values, and must give the same answer for the same input. Its
`[[falloff.handle]]` tables are data: Operandi draws them, and a drag only
changes values. In commands and scene files it is
`falloff.kit.<kit id>.<id>`; a scene keeps the values without the kit, and
leaves the falloff out until the kit is on. Guide:
[Falloffs](guide/src/kits/falloffs.md).

**Permissions.** `network` names programs on this computer
(`localhost`, `127.0.0.1` or `[::1]` with a port); kit API 2 allows no
other host. `folders` start with `{cache}`, `{data}`, `{documents}`,
`{home}` or `{temp}`. `programs` names the programs it starts
(`["Octane Standalone"]`). All three are shown when the kit is turned on
and in `operandi.kit.list`. Python isn't sandboxed: this is the kit's promise,
which the person weighs when trusting it; a kit that reaches further
breaks the contract.

**Volumes.** A kit makes a volume by writing a `.vdb` file that an
ordinary VDB Volume item shows (its File, the `vdbFile` channel). Python
writes one with:

```python
written = operandi.write_vdb(
    path,                  # inside the kit's [permissions] folders
    (nx, ny, nz),          # voxels per axis
    (x, y, z),             # corner of voxel (0, 0, 0), metres
    0.05,                  # voxel size, metres
    {"density": d, "temperature": t, "vel": ("vec3", v)},
    cutoff=1e-3,           # leaves with no voxel further than this from 0 are left out
    serve=False,           # True: also serve_volume, so the viewport doesn't read the file back
)                          # bytes written
operandi.serve_volume(path, dims, origin, voxel_size, grids, cutoff=1e-3)
operandi.forget_volume(path)
```

A grid is any buffer of float32 values (a numpy array, `array('f')`,
`bytes`; float64 buffers are converted): `nx*ny*nz` values, x fastest,
then y, then z, or three per voxel for a `("vec3", buffer)` grid. Names
are free; `density`, `temperature`, `flame`, `fuel`, `sdf`, `vel` and
`Cd` are the usual ones, and the VDB Volume picks its density and
temperature grids by name. Wrong lengths, a non-finite origin or voxel
size, more than 2^24 voxels (256³, the smoke solver's cap) or a name
not ending in `.vdb` raise `ValueError`; a path outside the kit's folders
raises `PermissionError`; nothing is written then. Missing folders are
made. The file is written under a temporary name and renamed, and the
GIL is released while it is compressed and written. `kit.folders` (the
`kit` that `start(kit)` gets) lists the kit's folders expanded on this
computer. Scripts outside kits may write anywhere for now (provisional).
A VDB Volume showing a file looks at it again at most every 250 ms and
reads it again when its size or time changed, keeping the old voxels on
screen meanwhile.

`serve_volume` (same arguments and checks) hands the voxels to the
viewport from memory under `path` without writing the file, and
`write_vdb(..., serve=True)` does both: the viewport shows them at once,
without reading the file back (unzipping a 128³ file takes longer than
writing it). A kit can serve while a slider is dragged and write once on
release; until then Cycles and export see the last written file.
Operandi keeps a copy until `forget_volume(path)`, until the path is
served again, or until the kit is turned off (all its paths are
forgotten then); a kit serves at most 64 paths at once (enough for a
sequence's read-ahead), the oldest is forgotten first. Served voxels
count against the VDB Volume's Max Memory like a read file. Only float
grids are served; the viewport doesn't draw vec3 grids. The example kit
[`examples/kits/procedural_volume`](../examples/kits/procedural_volume)
uses all of it.

**Licences.** The Python part runs inside Operandi, so it must be
GPL-compatible (MIT, BSD, Apache-2.0, LGPL, GPL).

Where it lives: `kit_manifest.rs` (the fields), `kit_meshop.rs` (ops),
`item_query.rs` and `channels.rs` (`tag:`), `operandi-python/src/kit_jobs.rs`
and `operandi.py` (jobs, `post`, `every`), `operandi-app/src/kits/kit_commands.rs`
(starting, commands). Tests: `operandi-python/src/tests.rs`
(`a_kit_starts...`, `a_kit_mesh_operation...`).

**Scene snapshot for bridges.** A kit that hands the scene to an
outside renderer (KIT-2, KIT-3) reads it with the query
`operandi.scene.snapshot [geometry:<ids>|all]`, in Python
`operandi.scene_snapshot(geometry=None)`: render size, the render camera
(world rows, horizontal field of view, lens shift, depth of field),
materials by tag (main values and image files), the top visible environment
(its image or its material, including gradient exponents, sun light ID,
sun direction and daylight settings as described in [Reading the scene](guide/src/kits/scene-data.md)),
every light that renders (kind, world rows, intensity with Dissolve and the
light material's opacity applied, colour, sizes and angles, and the render snapshot's own light keys: unit, Dissolve, scaled
area size and shape, falloff, ray visibility, light group, linking, a mesh
light's mesh and a dome light's radiance, from the same core description,
`render_snapshot_lights.rs`), the enabled Render Outputs (type, depth range,
Cryptomatte kind, file), every shown Replicator's copies as scatters (one per source
mesh: its id, count, revision and a world matrix per copy) and every mesh with id, visible, world matrix and `revision`.
Use `matrices:none` (Python `matrices="none"`) to poll scatter counts and
revisions, then request rows by scatter ID when its revision changes.
It reads the scene renders read: mesh stacks, deformers and animation
at the current time. A Mesh Instance names its source (`instance_of`)
and has the same `revision`, and each mesh carries its shader's render
flags (`render`: camera, shadows, reflection, refraction).
Geometry (points, polygons, tag per polygon, UVs and normals per polygon
corner, subdivision at its render level) comes only for the meshes named,
so a bridge polling with `operandi.every` asks again only when a
`revision` changed. `maps:all` or map names (Python `maps="all"` or a
list) adds each geometry mesh's vertex maps (UV, weight and colour) as
`maps`, in the mesh's map order, per point or per polygon corner and
following the render subdivision; `null` is a point or corner without a
value. See [Read every vertex map](guide/src/kits/scene-data.md#read-every-vertex-map-from-a-scene-snapshot). `transforms:true` (Python `transforms=True`) answers
only where things are, without evaluating materials, geometry or the
environment: the camera, the lights and each mesh's id, visible and world
matrix, where links, constraints and expressions put them, cheap enough for
a bridge that sends moves on every tick. It always
reads the current document and ignores the full-snapshot arguments `time`,
`geometry`, `matrices` and `lxo`.
`time:<seconds>` (Python `time=`) reads the scene
at another moment, posed and evaluated, without moving the document's
time; the answer's `time` gives current, fps, start and end. `lxo:true`
(Python `lxo=True`) adds `lxo`: the records an LXO import kept because
Operandi has no item for them, as the file had them (plug-in materials,
node graphs and settings, the shader tree, the render item, and the
extra channels plug-ins add to cameras, lights and meshes). Each has the
file's `id` and `kind`, its `name`, the Operandi `item` it became (if
any), `channels` (vectors as `name.X`), `links` (`graph`, `to`,
`ordinal`), `channel_links` leaving it (`from` channel into `to`'s
`to_channel`), `gradients` (keys `[position, value]`) and `keys` (a
keyed channel's keys `[seconds, value]`). Values from the file's setup
and scene action layers override the item's own. They are saved
with the scene, don't follow edits in Operandi, and LXO export doesn't
write them back. Without `lxo:true` a scene that has them answers only
`lxo_kept` {source (the file's name), items (how many)}, so a polling
kit asks for the records again only when that changes. The Octane Live Bridge kit (its own repository) uses it. Code:
`operandi-core/src/command_registry/scene_snapshot.rs`.

**Reading actions.** `operandi.actor.query` lists the actors, their actions
and which one plays. The query `operandi.action.query action:<id>` answers
one action's channels with their keys and, with `frames:0,12,24`, their
values, as the action plays them (its Interpolation included), whether it
plays or not. Nothing is switched, so there is no undo step and no event. The
rows have the fields of `operandi.anim.query` without `now`, `pending` and
`shadow`, plus `from`: `action`, `scene` (the keys outside every action show
through) or `setup`. `value` is what a channel without keys holds.
`action:none actor:<id>` reads the animation outside every action, also while
an action hides it. With `channels:` each named channel answers, held or not;
without, only what the action holds. An edit without a key isn't in an action
yet. An item in two actors shows what the first one plays; the answer is the
asked action's own, without the driven actions that play over it. With
action layers on, `values` is what all of them play
and `keys` are the active layer's (its id is in `layer`), as in
`operandi.anim.query`. `layer:none` answers the action without its layers,
`layer:<id>` what one layer holds (`from` is then `layer`, or `none` for a
named channel it doesn't hold). Code: `operandi-core/src/anim/actors/action_query.rs`.

**What only the window knows.** `operandi.views()` answers every 3D view,
`pick(point, view)` what is under a point of one (or under the pointer),
`snapping()` the snap targets in use, and `enabled(line)` whether a
command line can run now, with the reason when it can't. `pref(name)`
reads one preference and `layout()` names the layout showing. Only the app
answers these (`operandi.view.list`, `operandi.view.pick`,
`operandi.snapping.query`, `operandi.command.state`, `operandi.pref.query`,
`operandi.layout.query`). `scene_info(...)` is the MCP bridge's, with its
filters, and works everywhere.

**What the person has picked.** `shader_selection()` reads the Shader
Tree's selected rows, `node_selection()` the nodes selected in the
Schematic used last, `item_groups()` the item groups with the one picked in
the Groups tab, `paint()` the paint tool and its brush settings, and
`render_status()` the render under way and how the last one ended. Only the
app answers these (`operandi.shader.selection`, `operandi.graph.selection`,
`operandi.itemGroup.query`, `operandi.paint.query`,
`operandi.render.status`; code:
`operandi-app/src/commands/window_state.rs`). `vertex_maps(item)` names the
picked weight, morph, color and UV maps, and `render_settings_get()` and
`render_outputs_get()` read what the Render item and the Render Outputs
hold; those three work everywhere. All of them only read.

**Asking the person.** A kit's command, timer or `post`ed job, and any
script, can stop to ask. The dialogs are Operandi's own, so a kit gives
words and values and never draws one:

| Call | Shows | Answer |
|---|---|---|
| `message(text, title, kind)` | the text and OK | none |
| `ask(text, buttons, default, title)` | the text and the buttons | the index of the one pressed |
| `ask_values(title, fields)` | one row per field, as last accepted | `{key: value}`, `None` when canceled |
| `pick_file(mode, filters, start, multiple, title)` | the system's file panel (`open`, `save`, `folder`) | a path, a list with `multiple`, `None` when canceled |
| `status(text)` | the status line, without waiting | none |

`ask` presses its first button for Return, and for Escape the one named
Cancel, else the last, so put the harmless answer last. `ask_values`
takes a `[[panel.field]]`'s `key`, `label`, `kind`, `default`, `min`,
`max` and `choices`, plus `tooltip`; `color` is a kind too and `file`
isn't (use `pick_file`). Its accepted values are kept under the kit and
the title. The window stays live while a question is up, but no other
script or kit job runs until it is answered, so a timer shouldn't ask.
Where there is no window to ask in (the headless bridge, and the MCP
bridge's `python_run`), `message` and `status` print, `ask` answers
`default`, `ask_values` the fields' defaults and `pick_file` `None`. Code:
`operandi-app/src/commands/script_ask.rs`.

**Progress and Cancel.**

```python
with operandi.progress("Bake Frames", total=len(frames)) as bar:
    for frame in frames:
        if bar.cancelled:
            raise operandi.Cancelled
        bake(frame)
        bar.step(f"Frame {frame}")
```

This shows a window with a bar and Cancel once the job has run for half a
second; `bar.step(text)` counts a step, `bar.set(done, text)` says how
many are done, and without a `total` the bar only moves. `bar.cancelled`
turns True after Cancel. `raise operandi.Cancelled` then ends the job and
undoes everything it did; finishing normally keeps it. Report progress
from the start of a long job: that also keeps all of it within reach of
Undo. A script that doesn't look at `cancelled` can be stopped from the
same window two seconds later, which undoes it too. Any other error keeps
what the script did so far, as one undo step. Without a window there is no
bar and `cancelled` stays False.

**Following the viewport.** `operandi.view.camera`, in Python
`operandi.view_camera()`, answers the active 3D view's eye in the same
shape as the snapshot's camera (world rows, horizontal field of view,
projection, `ortho_width`), with the view's `aspect`, `size` in points,
`view` name and `through` (true in Camera view, which looks through a
camera item; `camera` is that item's id). Navigating in Camera view
moves the camera item only when the gesture ends, so a bridge takes the
view's eye for that camera meanwhile. Only the app answers it, since it needs the window. The
Octane bridge renders through it by default, at the render's width and
the view's aspect, so Octane follows while you navigate. Code:
`operandi-app/src/commands/view_camera.rs`.

**Saving into the project.** `operandi.project.paths`, in Python
`operandi.project_paths()`, answers the active project read-only: its
`name`, `root` and `folders` by kind (`renders`, `cache`,
`sourceimages`, `exports`, ... as full paths), or `null` without one.
A kit that writes renders or caches puts them in `folders["renders"]` or
`folders["cache"]` when there is a project (making the folder if it is
missing), and falls back to its own place otherwise. Kits can't make,
set or change a project. Only the app answers it. Code:
`operandi-app/src/commands/project_query.rs`.

**Naming files after the scene.** `operandi.scene.file`, in Python
`operandi.scene_file()`, answers where the open scene is saved, read-only:
`path` and `name` (`null` before its first save) and `modified` (unsaved
changes), as the MCP bridge's `scene_info` gives its document. An exporter
writes `<project cache>/usd/<scene>.usdc` with it. Only the app answers it
(same file).

## Kit UI: `[[menu]]` and `[[panel]]` (API 2)

Kits describe their UI as data and Operandi draws it (KIT-4); both parts
are optional and checked as strictly as the rest.

```toml
[[menu]]                          # an entry in the Kits menu
path = "Kits/Plasticity/Live Link"  # submenus, then the label; "Kits/" may be left out
command = "plasticity_link.liveLink on:true"
separator_before = true           # a separator above it
key = "Ctrl+Shift+L"              # optional, not used yet (see below)

[[panel]]                         # a panel, palette hash kit.<kit>.<id>
id = "link"                       # lowerCamelCase; full id plasticity_link.link
label = "Plasticity Link"         # the window's title
status = "Not connected"          # optional status line, set by the kit

[[panel.field]]                   # the kinds of [[meshop.field]] but item/items
key = "server"
label = "Server"
kind = "text"
default = "localhost:8980"
section = "Connection"            # optional: fields with one section share a box

[[panel.field]]                   # kind "file": a path, with a Browse… button
key = "lut"
label = "LUT File"
kind = "file"
extensions = ["cube", "csp"]      # optional: what Browse… offers (any file without)
save = false                      # optional: Browse… asks where to save a new file
folder = false                    # optional: Browse… asks for a folder
remember = true                   # optional: false for a value that isn't kept

[[panel.button]]
label = "Connect"
command = "plasticity_link.connect"
icon = "duplicate-item"           # optional, a built-in icon by its icon-grid name
section = "Link"                  # optional: buttons with one section share a row

[[panel.image]]                   # a picture from a file (a renderer's frame)
label = "Octane render"
path = "{cache}/OctaneRender/qkLiveBridge/out/frame.png"   # inside [permissions] folders
```

- **Menus.** Entries of every kit that is on make one **Kits** menu,
  before Help; it is there only while some kit adds entries, and entries
  come and go as kits turn on and off. Kit API 2 adds nothing to
  Operandi's own menus: a path starting `File/`, `Render/` ... is refused
  (a kit's importers already join File > Import). At most three submenus
  deep; the same path twice is refused. An entry for one of the kit's own
  commands is greyed, saying why, while the kit's Python isn't running. A `[[panel.button]]`
with `auto = true` is not shown and runs whenever a value of the panel
changes (once the pointer is let go), so the panel applies itself.
  `key` is checked and kept but not used, so kits that already write one
  don't start taking keys; a kit's keys are `[[keymap]]`s.
- **Panels.** Each panel is a palette listed under Layout >
  Windows/Palettes while its kit is on (it opens as its own window, and
  opens again after a restart). It is also a panel kind like Operandi's
  own: the "+" of a panel group, the Window menu and the viewport zones
  offer it, and `operandi.panel.show kind:{Kit Panel <kit>.<id>}` docks
  it. Layouts save the tab under that name; with the kit off it keeps its
  place and says so. Code: `operandi-app/src/window_layout/kit_panel_tab.rs`.
  `operandi.panel.popover
  panel:kit.<kit>.<id>` opens it as a popover near the pointer instead,
  as the Panels pie opens Operandi's own panels: it closes when the
  pointer rolls off unless pinned, and a pinned popover stays when another
  one opens. It shows the status line (a status
  of several lines shows a row per line: a list the kit keeps), the fields
  and the buttons, drawn by the shared form panel. A button runs its line,
  adding `key:value` for each panel value whose key is an argument of that
  command (the kit's `[[python.command]] args`, or an Operandi command's own
  arguments) and isn't on the line already. Angles are in degrees,
  percentages as shown, choices by index, except where the argument has a
  type (a kit's `[[command.arg]]` or an Operandi command's own): a
  `percent` argument gets the fraction (0.5 for 50) and a `choice` argument
  the chosen name, when it is one of that argument's choices. A
  `[[python.command]]`'s arguments have no type. A panel needs a field, a button
  or a status; `status` can't be a field's key. A `file` value is text
  with a Browse… button under it; the chosen path replaces the text. The
  kit can give a choice other names while it runs (a renderer's passes, a
  colour config's views): `operandi.panel_choices(panel, key, names)`, or
  the key `<key>.choices` of `operandi.kit.panelSet` with a JSON list. The
  chosen index stays when it still names something, else the first is
  chosen; turning the kit on again brings back the declared names. The
  kit can also show only the values that matter now (a renderer's
  settings of the chosen kernel): `operandi.panel_hide(panel, keys)`, or
  the key `.hidden` of `operandi.kit.panelSet` with a JSON list, hides
  those values and shows the rest; a section whose values are all hidden
  goes too. Hidden values keep their values and still fill a button's
  command.
- **Views.** A `[[view]]` is a kind of view-area panel, like the 3D
  and UV views: while its kit is on, every view area's content arrow
  lists it by its label, a viewport zone offers it on its strip and in
  its panel menu (`operandi.layout.zone zone:lower show:{Kit View
  <kit>.<id>}`; `window_layout/zone_kit_views.rs`), and the slot docks, tabs, tears off and saves
  with the layout (kind `Kit View <kit>.<id>`; with the kit off it says
  so and keeps its place). It shows `image` (a file in the kit's
  folders, loaded again whenever it changes) with zoom about the pointer
  (wheel), pan (middle button, or dragging), Fit (F or a double-click)
  and 100%; `info` is a JSON file in the same folders whose `info_keys`
  (`[label, dotted.key]`) make a line under the picture; `region` is one
  of the kit's commands: in Region mode a dragged rectangle runs it with
  `x0 y0 x1 y1` (0..1 from the picture's top left), Clear Region without
  them. "To Render Window" keeps the frame in the Render window, to save
  or compare it. `[[view.button]]`s run their lines from the view's top
  row; one with an `icon` shows only the icon (its label is the tooltip),
  `on = "dotted.key"` draws it pressed while that key of `info` is true,
  and `pick = true` makes it a picking tool: while it is pressed a click
  on the picture runs its line with `x y` (0..1), and `with:shift`,
  `with:command` or `with:shift+command` when those keys are held (a
  command that reads them lists `with` in its args); Esc lets it go. A `[[view.choice]]` is
  a drop-down in the same row: `items` (`[label, value]`) or `file`, a
  JSON file the kit writes into its folders (`{"items": [{"label",
  "value"}], "current": value}`, or a list of `[label, value]` pairs);
  choosing runs `command value:<value>`, and `current` (a key of `info`)
  shows the one in use. With `tabs = true` it is a row of buttons, one
  per entry, the current one pressed (a renderer's passes, as Octane
  Standalone lists them under its picture). With `settings_below = true` on the `[[view]]` the drop-downs,
  Fit, 100%, To Render Window and Region move to a row under the picture,
  and the top row keeps only the buttons. The key `click` of `info`, when
  it holds one of the kit's own command lines (`<kit>.…`), makes the
  picture a button: a click on it runs that line (a renderer's stopped
  picture: click to start). With `navigate = true` the picture is taken
  to show what the active 3D view sees (a renderer that follows the
  view, as the Octane bridge's Camera Follows 3D View does): the 3D
  view's own navigation drags, by the user's navigation preset (Alt+drag
  orbits, Alt+Shift+drag pans, Alt+Ctrl+drag zooms in the default one),
  turn, move and zoom the active 3D view from the picture, and the
  renderer follows; the picture itself doesn't pan for them. Camera
  view moves its camera item when the drag ends, as in the 3D view.
  Code: `operandi-app/src/kits/kit_view.rs` (`kit_view_navigation`).
- **Shared frames.** `shared` names a file in the kit's folders that a
  renderer writes each frame into in place (`shared_on`, a dotted key of
  `info`, shows it only while true; otherwise, and while the file has no
  frame, the view shows `image`). The view maps the file and samples
  only the part on screen at the screen's pixels, so an 8K frame (133 MB)
  costs about what a 1600 x 900 picture does; it polls for a new frame
  every 33 ms. The file, little-endian: a 64-byte header (`OPKF`, version
  1 as u32, the frame count `seq` as u64 at 8, the slot holding it as u32
  at 16, each slot's pixel capacity in bytes as u64 at 24), then two
  slots, each a 32-byte header (width, height and flags as u32 at 0, 4 and
  8, flags bit 0 for rows stored bottom first; the slot's own `seq` as
  u64 at 16) and up to its capacity of 8-bit RGBA pixels. The writer fills
  the slot the header doesn't name, pixels then slot header, then names it
  and counts `seq` up; it never shortens the file in place (a bigger frame
  goes into a new file renamed over it). Code:
  `operandi-app/src/kits/kit_shared_frame.rs`,
  `operandi-files/src/shared.rs`.
- **Stack views.** A `[[view]]` with `stack` (a JSON file in the kit's
  folders; `image` may then be left out) draws a layer stack in place of
  the picture, like a compositor's: `tabs` (`id`, `label`, and a `menu`
  for its right-click, run with the tab's id) with the
  shown `tab`, `columns` (`key`, `label`, `kind` check, label, choice or
  number, `width`, `choices`, `min`, `max`, `suffix`, `decimals`) and
  `rows`, top first (`id`, `depth`, `cells` by column key, a choice cell
  may be `{"value", "choices"}`, `open` when it has rows under it,
  `selected`, `dim`, `note`, `fixed`). With `time` (`start`, `end`,
  in frames) a timeline sits right of the columns. Its ruler sets
  the scene's time, and each row shows its `bar` (first and last frame) and
  `keys`. Operandi keeps nothing: every change runs the file's `command`
  (only one of the kit's own) with `action:tab|select|open|set|move|range|key|animate|drop`,
  `id:{row}` and the values (`key value`, `to place`, `start end`,
  `from to`); the kit changes its data and writes the file again, and
  the view reads it whenever it changes. The view's buttons stay in the
  top row. A row's `menu` and the stack's `menu` (the right-click menu of
  the space under the rows; its submenus also sit right of the tabs) are
  lists of entries: a command (`label`, `action`, `value`, `checked`), a
  submenu (`label`, `items`), a `separator`, or a setting (`field`: `key`,
  `label`, `kind`, `value`, `choices`, `min`, `max`, `suffix`, `decimals`,
  and `animated` for a stopwatch that runs `action:animate key
  value:true|false`); a setting runs `action:set key value`. An entry of
  a choice row in `tabs` style (a renderer's pass row) can be dragged onto
  a stack of the same kit: it runs `action:drop value` with the row it
  landed next to (`id`, `place above|below`), or none on the empty space; `no_drop` (`{value: reason}`) names values the stack refuses, and the reason shows while one is over it. U over the stack runs `action:reveal` (show or hide the values with keys). A number being dragged runs `action:preview key value` about ten times a second (show it, keep nothing) and `action:set` once on release, so a drag is one undo step. A choice column with `whip = true` gets an "@" pick whip: dragging it onto another top-level row runs `action:whip id key to:{row}`.

    ```toml
    [[view]]
    id = "render"
    label = "Octane Render"
    image = "{cache}/OctaneRender/qkLiveBridge/out/frame.png"
    info = "{cache}/OctaneRender/qkLiveBridge/out/status.json"
    info_keys = [["Samples", "spp"], ["Time", "stats.renderTime"]]
    region = "octane_bridge.region"

    [[view.button]]
    label = "Live"
    command = "octane_bridge.live"
    icon = "icons/live.svg"
    on = "live"

    [[view.choice]]
    label = "Pass"
    command = "octane_bridge.pass"
    file = "{cache}/OctaneRender/qkLiveBridge/out/passes.json"
    current = "pass"
    ```
- **Pictures.** A `[[panel.image]]` shows the PNG (or JPEG, EXR, TIFF)
  at `path`, as wide as the panel, under the buttons, and loads it again
  whenever the file changes (looked at about three times a second while
  the panel is open). The kit or the program it talks to writes the file;
  the kit draws no pixels itself (KIT-4). `path` starts with one of the
  `[permissions] folders` roots and must lie inside a declared folder.
  A picture bigger than the graphics card's largest texture (often 8192
  pixels a side) is scaled down to fit, keeping its shape. If showing a
  picture ever stops Operandi, the next start leaves that picture out
  (the view says why) until the file changes, so a saved layout can't
  stop Operandi from opening (#239). Kit views use the same loading.
- **Commands they run** must be the kit's own `[[command]]`s or `[[python.command]]`s, or Operandi
  commands; another kit's commands are refused.
- **Python.** `operandi.panel_set(panel, key, value)` and
  `operandi.panel_get(panel, key=None)` read and set the values
  (`"status"` is the status line); inside the kit's own code `panel` may
  be just the panel's id. They run `operandi.kit.panelSet` and the query
  `operandi.kit.panelGet`. Call them on Operandi's
  turn (in a command, a `post` or `every` function), never from your own
  thread.

- **Kept values.** Panel values off their default are kept in
  `kit-panels.json` in the data folder, whether the person or the kit set
  them, and are back before the kit's Python starts. A choice is kept by
  name, so one the kit names while it runs (`<key>.choices`) comes back
  once the kit offers it. `remember = false` on a field starts it at its
  default each time: use it for passwords (the file is plain text) and for
  values that only mean something while the kit runs. The status line and
  `.hidden` always start fresh, `auto` buttons don't run when values come
  back, and removing a kit forgets its values. An Operandi from before
  2026-12-24 refuses a kit that uses `remember`; set `min_operandi`. Code:
  `operandi-app/src/kits/kit_panel_memory.rs`.
- **Settings.** `operandi.settings.get(key, default)`, `.set(key, value)`,
  `.remove(key)` and `.all()` keep what isn't a panel value between
  sessions: JSON values in `kit-settings/<kit id>.json` in the data folder,
  written whole each time. The folder is beside the Kits folder, not in it,
  because every folder in there is a kit. Removing a kit forgets its
  settings; the Remove dialog offers Keep Its Settings when there are any
  (`operandi.kit.remove keepSettings:true`). Hosts without a data folder
  (the headless bridge) keep them until Python ends. Code:
  `operandi-core/src/kits/kit_settings.rs`.
- **Scene data.** `operandi.scene_data` has the same four functions for
  what belongs to one scene. The values are part of the scene: saved with
  it, undone with it, and kept as they are while the kit is off or not
  installed (KIT-1). A change is an undo step, or part of the running
  script's. Importing a scene into another doesn't bring them. Code:
  `operandi-core/src/scene_items/kit_scene_data.rs`.
- **Hearing about changes.** `sub = operandi.on(kind, fn, items=None,
  what=None)` calls `fn(event)` after something changed; `sub.close()` or
  turning the kit off ends it. The kinds and what each event carries are in
  the [Python reference](guide/src/scripting/python-reference.md). The rules:
  - Nothing is watched until a kit calls `on`. Then the app looks once a
    frame, between scripts. A drag is told when it ends, and an open tool's
    preview is not a change until the tool records a step.
  - Each event says its `cause`: `edit`, `undo`, `redo`, `load`, `time`, or
    `kit:<id>` when a kit's own job did it.
  - Several steps between two looks come as one. Moving in time is
    `time_changed` alone, not an `item_changed` for all that is animated.
    When 256 events wait for a slow kit they become one `resync`: read again
    what you need. That counts events, not items: one event lists every item
    a look found, however many there are.
  - The function can only read. Commands that edit and the functions that
    write are refused with a `CommandError`; it calls `operandi.post(fn)`
    to edit, as a step of its own. It is not cut off when it is slow:
    Python has its own thread, so the window doesn't wait for it.
  - What a kit can otherwise only ask for (the Action Center, work plane,
    symmetry, the current maps, the 3D views, preferences and so on) has a
    `*_changed` kind each. It carries only the cause, and several changes
    between two looks come as one. Each is compared only while a kit listens
    for it: about 0.4 ms a frame with all fifteen, in an unoptimised build on a
    small scene.
  - `item_changed` names an item's own changes only. A child of a moved
    parent isn't in it, and polygon tags count as `mesh`.
  - `settings_changed` goes only to the kit whose settings they are, from
    its Preferences page, `pref.value`, Reset or its own code
    (`operandi.settings`). Its cause is `edit` or `kit:<id>`.
  - `render_settings_changed` says which of the Render item's rows changed:
    the renderer picked, a kit renderer's own settings (by renderer and
    key), or any other row. Undo and redo tell it too.
  - Only the app looks for changes: `on` raises `CommandError` in the
    headless bridge. `scene_closing` is left out on purpose: a kit's turn
    comes after the scene is gone, and `scene_loaded` already says so.
  - Code: `operandi-core/src/kits/scene_changes.rs` (what changed) and
    `operandi-app/src/kits/kit_changes.rs` (who hears it) with
    `kit_state_changes.rs` (the ask-for-it kinds). API 4 workers
    have their own events (`editor/kit_events.rs`).
- **A Preferences page.** `[[setting]]` rows (`key`, `label`, `kind`,
  `default`, `min`/`max`, `choices`, `extensions`, `folder`, `hint`,
  `section`) make the page Preferences > Kits > <kit name> while the kit is
  on. They are the kit's settings above: `operandi.settings.get(key)` gives
  a row's value, its default until someone changes it, and `.set` refuses a
  value that doesn't fit the row. `pref.value kit.<kit id>.<key>` sets or
  reads one. Values are metres, radians and fractions, as in every table
  but `[[panel.field]]`. The file holds only values off their default, and
  a choice by its name. Reset Panel and Reset Preferences put the rows back
  and leave the kit's other settings alone. An Operandi from before
  `[[setting]]` refuses the kit; set `min_operandi`. Code:
  `operandi-core/src/kits/kit_setting_rows.rs`,
  `operandi-app/src/kits/kit_setting_page.rs`.

## Forms and keys: `[[form]]` and `[[keymap]]` (API 2)

A kit's own entries in Operandi's menus, toolbox, tool bars and pies, and
its keys. For kit authors:
[Kit forms and keys](guide/src/kits/forms-and-keys.md). The manifest names
form files and lines (`operandi-core/src/kits/kit_interface.rs`); the app
does the rest.

- **Forms** (`operandi-app/src/kits/kit_forms.rs`). The form store
  (`command_form.rs`) has a kit layer over the shipped forms and under the
  person's copies. Reading the Kits folder fills the whole layer again
  from the kits that are on, so a kit that goes off leaves nothing behind.
  Ids start `kit.<kit id>.`. A slot names a shipped form or one of the
  kit's own (UIC-214). The person's copy (UIC-216) outlives the kit, its
  lines then unknown (UIC-221).
- **Pies**: kit entries fill empty places only (UIC-309), and only when the
  pie opens: the Form Editor draws the pie without them.
- **Toolbox tabs** count on after the person's own (`Category::User`) and
  aren't saved.
- **The mode bar** has a slot form, `bar.mode`, shipped empty and drawn by
  `window_layout/mode_bar_kits.rs` after the last of Operandi's own parts,
  so it overflows first (UIC-323). The top bar, view headers and the
  timeline stay closed (Jason, 2026-12-24).
- **Pictures** (`operandi-app/src/kits/kit_icons.rs`): any square picture
  from the kit's own folder on the kit's own buttons (Jason, 2026-12-24);
  Operandi's own icons still come from the icon studio. A path is checked
  and made absolute when the kit is read; `x.light.png` beside `x.png`
  shows in light colours.
- **Properties sections**: `[[properties]]` (core `kit_properties.rs`, app
  `kit_property_ui.rs`). A row runs `item.channel`,
  `operandi.rig.userChannelSet` or `pref.value`, so scripts do the same.
  `item.channel` also sets the fields of an API 4 kit's data on an item
  (`<package>.<field>`), which it could only read before.
  A channel row with [`create`](guide/src/kits/forms-and-keys.md#rows-that-add-their-channel)
  (core `kit_channel_rows.rs`, app `kit_channel_row_ui.rs`) adds its own
  user channel on the first change, through `operandi.rig.userChannelAdd`
  and `userChannelSet` in one undo step. Lights hand theirs to renderers
  as `user_channels` in the render snapshot and `operandi.scene.snapshot`.
  A [Material section](guide/src/kits/forms-and-keys.md#a-button-on-a-material-layer)
  adds buttons to Material Ref and can match an active renderer id.
  API 3 renderer kits can also bind [inline fields](guide/src/kits/forms-and-keys.md#edit-a-renderer-setting-on-a-material-layer)
  to a renderer setting keyed by exact Material tag.
- **Keys** (`operandi-app/src/kits/kit_keys.rs`) are looked at only when no
  other binding answers a key press. Whether one works is worked out from
  the live key map each time: any binding with the same chord and an
  overlapping scope turns it off, more specific or not.
- **Hidden**: `kits.toml` holds `hidden_interface` (the Kit Manager's
  switch) and `keys_off`. Both go with the kit when it is removed.
- A form or key that can't be used is a problem of the kit in the Kit
  Manager; the rest of the kit loads.

Not in API 2 yet: lights and instances in the
snapshot, `mesh_set` with normals and hard edges.

Kit panels' values from Python: `operandi.panel_set(panel, key, value)` and
`operandi.panel_get(panel, key=None)` (`"status"` is the status line;
inside the kit's own code `panel` may be just the panel's id). Menu entries
and panel buttons may run the kit's `[[python.command]]`s, passing the
panel's values for the command's `args`; an entry for one is greyed,
saying why, while the kit's Python isn't running.

## What's next

Later steps, each a small merge; API 1, 2 and 3 kits keep working
through all of them:

- exporters through the same helper route;
- Modo-style kits, step by step, each step flipping rows of `PART_RULES`
  (and the port report) to works: help, script aliases, key mappings and
  icons (step 3), forms such as menus, toolbars and pies (step 4), Python
  scripts (step 5), Python commands and user values (step 6), then scene
  access;
- renderer kits slice B (live, progressive frames in the Preview, a
  change feed, renderer settings declared as data) and slice C
  (renderer-owned nodes and outputs; kit item kinds and materials are
  done), then USD
  snapshots;
- an in-app list of kits to download.

If your kit needs one of these sooner, say so in an issue: the order
follows what kit authors need.
