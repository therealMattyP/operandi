# operandi-app

The egui/eframe application: panels, toolbox, Tool Properties, viewport
input and wgpu drawing, menus, preferences, dialogs and OS windows. It
turns input into core commands and draws the result. About 370k lines in
34 area folders.

## Read these first, in this order

1. `src/main.rs`: start-up, the `Operandi` struct (the app's state) and
   `update`, the frame loop. Skim it; it calls into every area.
2. [`commands/`](src/commands/README.md): how a command from a button,
   menu, shortcut, script or the MCP bridge reaches core, and the
   whole-app tests.
3. [`window_layout/`](src/window_layout/README.md): panels and the shared
   form component that draws every property panel and dialog.
4. [`viewport/`](src/viewport/README.md), [`view/`](src/view/README.md)
   and [`graphics/`](src/graphics/README.md): the 3D view's input,
   helpers and GPU drawing.
5. [`tools/`](src/tools/README.md): Tool Properties and the guard tests
   that keep drags fast and undo honest.

[`deformers/`](src/deformers/README.md) is a good first area to change:
nothing else in the app depends on it.

## Areas

Each folder has a README. Sizes are rough line counts on 2026-12-01.

| Area | What it is | Size |
|---|---|---|
| [`anim/`](src/anim/README.md) | Animation UI | 7k |
| [`commands/`](src/commands/README.md) | Command handlers, history, MCP and Python | 17k |
| [`controls/`](src/controls/README.md) | Shared controls and looks | 11k |
| [`create_tools/`](src/create_tools/README.md) | Main tab tools UI | 15k |
| [`deformers/`](src/deformers/README.md) | Deform tab and falloff UI | 8k |
| [`duplication/`](src/duplication/README.md) | Duplicate tab UI | 1k |
| [`edges/`](src/edges/README.md) | Edge and Vertex panels | 5k |
| [`files/`](src/files/README.md) | Open, save, import, scenes and reports | 18k |
| [`graphics/`](src/graphics/README.md) | GPU drawing | 28k |
| [`input_devices/`](src/input_devices/README.md) | Keyboard, mouse, tablet and 3D mouse | 7k |
| [`items/`](src/items/README.md) | Items list, Properties, Mesh Stack panel | 16k |
| [`kits/`](src/kits/README.md) | Kits in the app | 4k |
| [`layouts/`](src/layouts/README.md) | Layout files and the dock tree | 0k |
| [`materials/`](src/materials/README.md) | Shading tab and display shading | 9k |
| [`menus/`](src/menus/README.md) | Menu bar, pie menus and pop-up menus | 7k |
| [`nodes/`](src/nodes/README.md) | Node editor, graph editor and MaterialX UI | 6k |
| [`painting_ui/`](src/painting_ui/README.md) | 3D painting UI | 13k |
| [`polygons/`](src/polygons/README.md) | Polygon tools UI | 13k |
| [`presets/`](src/presets/README.md) | Preset browser, libraries and value presets | 13k |
| [`render/`](src/render/README.md) | Rendering, preview, cameras, lights and environments | 24k |
| [`rigging/`](src/rigging/README.md) | Rigging UI | 4k |
| [`sculpting/`](src/sculpting/README.md) | Sculpting UI | 4k |
| [`selections/`](src/selections/README.md) | Selection UI | 3k |
| [`settings/`](src/settings/README.md) | Preferences, colour themes and the input map | 13k |
| [`slicing/`](src/slicing/README.md) | Slice, cut, drill and boolean UI | 3k |
| [`theme/`](src/theme/README.md) | The app's colours | 0k |
| [`tools/`](src/tools/README.md) | Tool lifecycle UI | 15k |
| [`topology_tools/`](src/topology_tools/README.md) | Topology mode and Topology Pen UI | 2k |
| [`transforms/`](src/transforms/README.md) | Transform dialogs and symmetry UI | 2k |
| [`uv/`](src/uv/README.md) | UV editor and UV dialogs | 4k |
| [`uv_view/`](src/uv_view/README.md) | A view in UV space | 1k |
| [`view/`](src/view/README.md) | 3D view helpers | 26k |
| [`viewport/`](src/viewport/README.md) | One 3D view's input and drawing | 14k |
| [`window_layout/`](src/window_layout/README.md) | Panels, docking, forms and the workbench | 50k |

## How the app is built

- Most areas add `impl Operandi` blocks to the one `Operandi` struct in
  `main.rs`, and `main.rs` calls into every area. That loop is the
  current design ([AREA_DEPENDENCIES.md](../../docs/AREA_DEPENDENCIES.md)).
- Tests live next to the code as `*_tests.rs` in the same folder. They are
  all modules of the app's one test program, so `scripts/check-fast.sh
  <name>` or `cargo test --locked -p operandi-app <name>` runs them.
- Toolbox tabs, menus and pies are data in `assets/forms/*.json`; shipped
  layouts in `assets/layouts/`; rendered icons in
  `assets/rendered-icons/`.
