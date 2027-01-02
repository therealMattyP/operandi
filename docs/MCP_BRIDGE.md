# MCP bridge

Status: first slice built (2026-11-03). Crate `crates/operandi-mcp`.
Built into the app (Window > MCP Bridge) on 2026-11-03.

The bridge lets an agent drive Operandi headlessly over the Model Context
Protocol: read scene and mesh state, change the selection, run tools and
one-shot commands with parameters, and undo or redo. The research side can
then run one recipe in each application and compare results. Nothing in this
repo talks to Modo or compares against it; the comparison happens on the
research side.

## Shape

```
agent (MCP client)
   │  JSON-RPC 2.0, one message per line
   ▼
operandi-mcp  (sidecar binary)
   protocol.rs   initialize / ping / tools/list / tools/call
   bridge.rs     MCP tool → operandi_core::Command, scene → JSON
   ▼
operandi_core::Editor   (same dispatch, history and validation as the app)
```

Think of `Editor` as the hypervisor and the GUI as one management console:
the bridge is a second console on the same control plane, not a separate
modeling implementation. Every edit goes through `Editor::dispatch(Command)`,
so selection rules, symmetry, falloff, history labels and refusals are the
app's own.

Renderer kits can query `operandi.shader.tree` before editing an older scene.
The returned IDs include groups derived from its material tags. A new
`operandi.shader.addGroup` uses the first free numbered suffix starting at
` (2)` when the tag name is taken.

In `operandi.scene.snapshot`, `opacity_tex` is an optional direct opacity
image path (white is opaque). A Dissolve image, mask or cutout needs the
folded `opacity_osl` shader. A Dissolve image contributes one minus its value.

### Transport

The MCP **stdio** transport: the client launches `operandi-mcp`, writes one
JSON-RPC message per line on stdin, and reads responses from stdout.
Protocol revisions 2025-06-18, 2025-03-26 and 2024-11-05 are accepted;
an unknown request gets the newest. No async runtime and no new third-party
dependencies (only `serde_json` and `glam`, already in the workspace).

Successful MCP tool replies carry a JSON object in `structuredContent`.
For tools that return a list, such as `graph_kinds` and `graph_types`,
the list is at `structuredContent.value`. The text content carries the
original JSON result.

```bash
cargo build -p operandi-mcp
# Claude Code / any MCP client:
claude mcp add operandi -- /path/to/target/debug/operandi-mcp
# Batch mode, no client: run a recipe and print one JSON line per step.
target/debug/operandi-mcp --recipe recipe.json
# With the kits that are on in Operandi (--recipe may follow).
target/debug/operandi-mcp --kits [DATA_FOLDER]
```

`--kits` turns on the kits of the installed Operandi's data folder
(`OPERANDI_DEV_DATA`, or the folder given) in the headless scene:

- Kit API 4 kits start if their files are the ones the person approved in the
  Kit Manager. Their commands, Mesh Stack steps, channel drivers, timers,
  `start` and `stop` run. Tools, widgets and item drawings need the window.
- From kits of API 1 to 3 it takes commands made of command lines, importers,
  item kinds, materials and renderers. A `[python]` part starts only if its
  kit has a renderer that runs a `command`, which `render` then uses.
- What kits print, and why one didn't start, goes to stderr.
- It is off unless asked for, so a recipe gives the same result on every
  machine. Nothing in the session can approve a kit.

`command_run` of a command that a kit's function runs waits for it, in the
running app too, and answers with what it returned as `value`.

A recipe is a JSON array of `{"tool": "<mcp tool>", "arguments": {...}}`.
It stops at the first failing step and exits 1.

### Inside the running app

The app answers the same messages against the scene on screen. Two ways in:

| Launch command | Scene it drives |
|---|---|
| `operandi-mcp` | its own headless scene (no window, no GPU) |
| `operandi-mcp --kits [FOLDER]` | the same, with the person's approved kits |
| `operandi-mcp --attach [SOCKET or N]` | the running app's scene, via Window > MCP Bridge |
| `operandi-mcp --list` | prints the running copies' numbers, sockets and process ids |

```bash
claude mcp add operandi-live -- /path/to/target/debug/operandi-mcp --attach
```

**Without building anything** (2026-12-17): the app is its own helper.
`Operandi --mcp-attach [N | SOCKET]` and `Operandi --mcp-list` do what
`operandi-mcp --attach` / `--list` do (`operandi_mcp::client`), and open no
window. Release and test builds ship no `operandi-mcp`, so this is the way
in for testers. Because a test build's folder is named after its commit,
the app keeps one launcher at a fixed path, `~/.operandi/bin/operandi-mcp`
(Windows: `%USERPROFILE%\.operandi\bin\operandi-mcp.cmd`, started as
`cmd /c <path>`; `OPERANDI_MCP_LAUNCHER_DIR` moves it), that runs the app
that wrote it last with `--mcp-attach`. Every copy rewrites it when its
bridge turns on, so an AI app set up once keeps working with each new
build. On Linux the launcher names the AppImage file (`$APPIMAGE`), not
its per-launch mount. A macOS app running translocated (opened from
Downloads without being moved) is refused, since its path vanishes.

**Window > Copy MCP Setup** (`operandi.mcp.copySetup`) turns the bridge on,
refreshes the launcher, and copies the `mcpServers` JSON for it
(`operandi_mcp::client_setup`). Guide: docs/guide/src/scripting/ai-apps.md.

```bash
# What Copy MCP Setup points at; for a terminal client:
claude mcp add operandi -- ~/.operandi/bin/operandi-mcp
codex mcp add operandi -- ~/.operandi/bin/operandi-mcp
```

- **Default:** on in development/QA builds (including `scripts/bundle-dev.sh`
  bundles), off in packaged release builds (`OPERANDI_MILESTONE1_PACKAGE=1`).
  Once the person switches it on or off in the menu (or with Copy MCP
  Setup), that choice is kept in `mcp-bridge.txt` in the data folder and
  wins over the build's default at every later launch, in any build
  (Jason, 2026-12-17). `OPERANDI_MCP=1` or `OPERANDI_MCP=0` at launch
  overrides all of these. An
  always-open control socket is fine on a dev machine and not something to
  ship switched on.
- **Toggle:** Window > MCP Bridge (checkmark). While on, the window title ends
  in `· MCP` (`· MCP 2` and so on for a later copy, below) and the status
  bar names the socket.
- **Socket:** a Unix domain socket at `$TMPDIR/operandi-mcp.sock` (Windows:
  `%TEMP%\operandi-mcp.sock`) or `OPERANDI_MCP_SOCKET`. Not a network port:
  nothing off the machine, and no other user on it, can connect. On macOS
  and Linux the file is owner-only (0600). On Windows (10 version 1803 or
  later, which have AF_UNIX sockets) it gets a protected access list with
  one entry, full control for the user running the app, and nothing
  inherited from its folder; Windows checks that list on every connect
  (`socket_access.rs`). A stale socket from a crash is replaced.
- **Several copies at once** (2026-12-04): a copy that finds the default
  socket live takes the next free one, `operandi-mcp-2.sock`, `-3` and so on
  (up to 16), and its title says `· MCP 2`. A copy launched with
  `OPERANDI_MCP_SOCKET` uses exactly that socket, or none if it's taken.
  `--attach` with no argument connects to the lowest-numbered running copy
  (and says so on stderr when there are several); `--attach 2` picks the
  second; `--list` shows them all. A socket is "running" while its
  `<socket>.lock` is locked; the lock also holds the serving process id
  (on Windows, where a locked file can't be read, `<socket>.pid` does).
  Copies share one data folder: the Render window's Recent Frames are
  safe to share (each render claims its own slot id, and saving the list
  keeps the other copies' renders), but preferences are still written
  whole by each copy, so the last one to save wins. To keep a copy's
  preferences apart, start it with its own data folder,
  `OPERANDI_DEV_DATA=<folder>`.
- **Threads:** socket threads only move JSON lines. Each request runs on the
  UI thread between frames (`crates/operandi-app/src/commands/mcp.rs`), against the
  app's own `Editor`, so undo labels, the viewport and the person's Undo all
  see the agent's steps.
- **The person at the keyboard wins.** Editing calls are refused (as
  `isError` results) while a dialog is open, a drag is in progress, or a tool
  is active in the app; the refusal names the dialog, and `scene_info`
  reports it as `dialog` (null when none). No bridge call opens a dialog
  (an `app_command` line that does is an error, and the dialog waits for
  the person). `app_command` and `pointer_stroke` act as the person does,
  and `help_point` and `lesson` leave the scene alone, so an active tool
  doesn't refuse them; a dialog or a drag still does.
  `scene_new` / `scene_load` are refused while the
  document has unsaved changes (`discard: true` throws
  them away instead, and says so in `discarded_unsaved_changes` and the
  status bar; never without it), and go through the app's own New/Open paths
  so app-wide settings, the saved copy and the title stay right.
  `scene_load` opens `.opscene` only. Reads (`scene_info`, `mesh_get`) and
  `scene_save` always run. `scene_save` is Save As (the document takes
  that path and its title loses the `*`), so `scene_new` works after it;
  `copy: true` saves a copy and leaves the document alone. `scene_revert`
  reopens the document's file, dropping unsaved changes. `scene_load` of
  the file that is already open reads it from disk again (so an edit made
  to the file shows); a file open in another scene tab is switched to and
  read again. If that tab has unsaved changes it is refused, unless
  `discard: true` throws them away; the scene you leave keeps its own.
- **Later answers.** `viewport_capture` and `render` are answered on a
  later frame: the request waits on its socket thread while the app keeps
  drawing, so the bridge never blocks the window. A capture gives up after
  10 s (no frame drawn: window hidden); a render answers when done or when
  its `timeout` (default 120 s) runs out, saying it is still rendering.

## Command surface

| MCP tool | What it does | Core mapping |
|---|---|---|
| `scene_info` | items (id, name, parent, `visible` (the eye), `shown` (after parents' eyes), `display_visible` (Display tab, 3D view only), `kind` (the words `item_query.rs` `kind` lists, shared with `item_get` and `operandi.item.list`), transform, counts of the Base Mesh, `evaluated` counts after its Mesh Operations when it has any, `bounds`: world-space {min, max, size} of the geometry as renders show it, Mesh Operations and a Reference item's whole file included, in any mode; null for an Instancer; exact unless rotated), selection, live tool, symmetry, undo/redo labels, `document` {path, name, modified}, in the app `recent_commands` (the newest 12 command records: `line`, `source` such as key, menu or bridge, `ok`, `time` in seconds since launch; scripts/real-keys.py reads them), and `references`: each Reference item's id, name, parent, `file`, `state` (ok or missing, with `error`), `changed_on_disk` (a worker saved a newer version: run `command_run reference.reload` with its `item`) and the file's `items` (name, kind, parent index, faces). `reference.add` / `reload` / `makeLocal` run through `command_run` without the app. A big scene is read in parts (`scene_info_filter.rs`): `under` (an item and everything below it), `name` (case-blind, `*` wildcards), `kind` and `within` ({min, max} world box) filter the items, `brief` keeps id, name, kind, parent and bounds, `history: false` drops the undo/redo labels, `offset` / `limit` page them; the answer then carries `total` and, while more remain, `next_offset` | reads `Editor` (app: its document) |
| `mesh_get` | vertices, polygons (vertex loop, material, part), edges, the smoothing rule; item or world space. Faces no longer carry `smooth` (it never changed shading); shading comes from `smoothing`, set with `command_run smoothing.set` | reads `Scene` |
| `scene_new` | fresh scene with one empty mesh, no history; `discard: true` to throw away unsaved changes in the running app (headless it always replaces the scene); answers `discarded_unsaved_changes` | `Editor::default` + `NewMesh` |
| `scene_load` / `scene_save` | `.opscene` files (`scene_save {path, copy?}`) | `persistence::load`, `Editor::save_committed` (app: File > Save As) |
| `scene_revert` | app only: reopen the document's file, dropping unsaved changes | app's open path |
| `scene_import` | add an OBJ, STL, glTF/GLB, GEO, PLY, FBX, Alembic, 3MF or USD file's meshes to the open scene (`{"path": "/x/vase.obj"}`): same reader and File I/O preferences as File > Import, but the scene is kept (File > Import replaces it); the meshes come in as separate items with no hierarchy and their transforms baked into the points, except USD (.usd/.usda/.usdc/.usdz), whose Xform hierarchy arrives as parented items with local transforms (the import dialog's defaults; docs/BEHAVIOR-USD-IMPORT.md); the file's material groups join when the scene has none for their tags, the new items become the selection; one undo step "Import <file>"; answers `imported` [{id, name, parent}] and the reader's `notes`. Never opens a dialog: a missing, unreadable or unsupported file (`.lxo`, `.opscene`) is an error and nothing changes. Scripts reach the same step as `operandi.scene.import` (Python `operandi.import_file`) | `Editor::import_into` (`interchange/import_into.rs`) → `LoadPreset` (Assembly) |
| `select` | mode plus vertices/edges/faces by index; replace or add (add keeps what is selected on other meshes); `item` makes that item active in any mode; one "Selection" undo step | `Mode`, `SelectItem`, `AddItemSelection`, `BeginSelection`, `ClearSelection`, `Select`, `EndSelection` |
| `selection_op` | grow, shrink, loop, ring, all, invert, connected, boundary, more, less, between, close_loop, convert | `Selection(SelectionOperation)` |
| `tool_run` | activate a tool, set parameters, commit; one undo step (Element Move: `{"tool": "ElementMove", "params": {"tweak": {"vertex": 3}, "delta": [x, y, z]}}`, also `edge: [a, b]` or `polygon: n`; optional `"tweak_options": {"mode": "Auto Center", "range": 1.5, "connect": "Use Connectivity", "shape": "Smooth"}`) | `Activate` → `Preview` (or `ConfigureSmoothShift`) → `Apply` for primitives and Smooth Shift/Thicken → `Drop` |
| `command_run` | one-shot commands (poly.*, edge.*, vert.*, item.*, symmetry.set, select.symmetrical, smoothing.set); an argument the command doesn't take is an error | the matching `Command` variant |
| `command_help` | a short list of every command; `command` gives one's arguments: name, type, unit, default (below); `find` gives every command with those words, at most 20 in full; `command` also takes a Mesh Operation type (`curve.sweep`) or a selection operation type (`operandi.edgeAngle.selop`) and answers its values, units and defaults (`command_help_types.rs`) | `crates/operandi-mcp/src/commands.rs` |
| `primitive_add` | Cube, Sphere, Cylinder, Cone, Ellipsoid, Torus, Capsule, Arc or Tube (any case) on the active mesh from the tool's Reset values plus the given settings; `position` is the centre in **world space** (below), e.g. `{"shape": "torus", "params": {"ring_radius": 1, "sides": 32}}` or `{"shape": "tube", "params": {"points": [[0,0,0],[0,1,0]]}}`; one undo step | Cube/Sphere/Cylinder: `Activate` → `Preview` → `Apply` → `Drop`; others `ArmCone`/`ArmEllipsoid`/`ArmShape` → `Configure…` → `Apply` → `Drop` |
| `item_get` | one item's kind, transform and own properties (camera lens, film, clipping, depth of field, resolution; light type, intensity, colour, shape; a mesh's counts, `evaluated` after its Mesh Stack and `smoothed` with its smoothed polygons refined (`view_faces`, `render_faces`), its subdivision levels and polygon kinds, and its `mesh_stack`: each step's values, selection rows, `falloffs` (the falloff items it uses, with enable, invert and blend) and status; an Instancer's, generator's or Push Apart's settings as their `*.set` command takes them, which `merge: true` changes in part; an Instancer's `picked_copies`, and with `copies: true` each copy the view shows: instance id, item copied, world position, rotation in radians, scale, shading random, its point's time offset and speed, colour and named attributes when it has them, override, at most 10,000), each with its unit | reads `Scene` |
| `shader_tree_get` | the shader tree top row first (id, parent, depth, name, type, effect (textures, shaders and outputs), eye, group tag, material); with `layer`, one layer in full: Layer block, channels with units, Gradient input and keys, Vertex Map map, Image Map image | `Scene::render_shader_tree` |
| `graph_query` / `graph_kinds` / `graph_types` / `graph_can_connect` | the node graph's read tools (NG-392): a level's nodes, typed ports (channel, own `value`, `live` with `live: true`), wires, groups and nodegraph ports; the kinds the Add menu makes; the port types; whether a wire can be made and what it would replace, or why not. Nodes may be given by name (`{name:Arm}`). Make the wire with `command_run operandi.graph.connect`. Read only | `rigging/graph_query.rs` |
| `material_get` / `material_set` | one Material's channels by material tag (`poly.setMaterial` name, default "Default"), Material layer name or `layer` id, e.g. `{"material": "Red", "diffuse_color": [0.8, 0.05, 0.05], "roughness": 0.25, "metallic": 1}`; also shading_model (Operandi's, or a kit's as `<kit id>.<name>`), name, enable, opacity, blend; a material tag with no Material yet gets one (as `poly.setMaterial` makes it) in the same undo step | `ShaderTreeEdit::Replace` (the Shading panel's edit) |
| `shader_layer_add` / `shader_layer_set` | add a layer (material, group, folder, shader, constant, image_map, gradient, vertex_map, variation, process, occlusion, node_material, or a procedural) into `parent` or a `material`'s group, then set it; or change one layer: effect, Gradient `input` and `value_keys` / `color_keys`, Vertex Map `map`, Image Map `image` (a scene image's name or id, or a PNG/JPEG path; a file of a loaded image sequence is the sequence), group `tag`, `channels` (a channel can also go at the top level, e.g. `"roughness": 0.3`, as in `material_set`); one undo step; `texture_size` in metres sizes a texture not placed by UVs. `shader_layer_add` also answers the layer's `locator` item. Both, and `material_set`, answer a `note` when the settings can't show (`shading_notes.rs`) | `ShaderTreeEdit::Add`, `Replace`, `SetImage` |
| `subdivision_set` | make polygons `polygon_type` (face, subdivision or catmull_clark) whatever they were, or Shift+Tab / Tab (`toggle`: subdivision or catmull_clark), on the selected polygons (all when none, or outside Polygon mode) and the mesh's levels and boundary rules; one undo step | `ToggleSubdivision`, `SetSubdivision` |
| `camera_set` / `light_set` | camera or light properties, one undo step | `EditCamera` / `EditLight` (the panels' edits), `SetRenderCamera` |
| `environment_set` | the environment (Shader Tree > Environments): type, zenith/sky/ground/nadir colours, exponents, haze, intensity, visibility, fog (stored; not rendered yet) and `image` (an HDRI, as Load Image…); default the top environment, made when there is none; one undo step "Environment Properties"; answers the environment as `item_get` reports it (`item_get` on an environment item gives the same `environment` block) | `item.channel` on the environment and its Environment Material, `SetEnvironmentImage` |
| `view_set` | app only: a view shows a named view or looks through a camera, and its `shading` style (wireframe, solid, vertex_map, shaded, texture, default, advanced, gooch, cel, reflection; the Display menu's names work too); `viewport` (index, 0 = first) picks the view and makes it active, default the active view; answers view, shading, viewport and the viewport count. Not saved with the scene, not an undo step | Camera view; `view3d.shadingStyle` |
| `panel_show` | app only: bring a side panel's tab to the front (`items`, `shader_tree`, `groups`, `properties`), adding a closed one back to its group, so a capture or screenshot shows it; answers both groups' tabs and front tab. Layout only: runs with a dialog open, opens none | panel groups (the tab strip's click) |
| `app_command` | app only: one of the app's own command lines, as typed on its command line (`{"line": "operandi.paint.airbrush"}`): paint tools, `operandi.paint.set`, `operandi.paint.addTexture …`, `operandi.image.*` and every other app command `command_run` can't reach; an `operandi.python.run` line waits up to a minute for a script that still runs, then starts its own; recorded in the History tab as a bridge line; answers the state echo, `line` and `status` | the app's command line (`execute_reporting`, source bridge) |
| `pointer_stroke` | app only: press, drag and release in a viewport, one point per frame (below); answered after the release | scripted pointer events in `raw_input_hook` (`commands/mcp_pointer.rs`) |
| `viewport_capture` | app only: PNG of the active view (current, a named view, or through a camera), saved and returned as an image; `frame_item` (an id or a list) fits the view to those items for the picture, `full_copies` draws Instancer copies shaded instead of as boxes, `clean` hides wireframes, points, selection colors, glyphs and grids; all go back afterwards | eframe screenshot, cropped to the view |
| `layout_check` | checks one part of a multi-agent build against its layout, in millimetres, changing nothing: the layout (inline `layout`, a JSON `layout_file`, or neither: the session's blocking items tagged `layout.part`, see `layout_get`) gives each part `proxies` (boxes `min`/`max` and upright cylinders `centre`/`radius`/`height`, world space, Y up), `contacts` (`floor` with `y` default 0, `wall` with `z`, `top` with `y`, `on` with `y`, `point` [x, z] and `radius`), `allowed_overlaps` and `tolerance_hull` / `tolerance_contact` (default 0.005 m); the part's geometry is the given `items` (a Reference item covers its file, an item its children), else the items named like the part (an item called the part, or a Reference item whose file is `<part>.opscene`), else, with a `layout` or `layout_file` (a worker's own scene), every shown mesh but tagged proxies; reading the layout from the scene's tags needs `items` or a named item; answers `pass`, `bounds`, `hull` (worst point outside the part's proxies), each contact's `off_mm` and `collisions` (other parts' proxies its vertices or polygon centres reach into, deepest first, with `allowed`; `depth_mm` is the deepest point's distance to that proxy's nearest face). A moved part fails both its contact and its hull. Storm pictures have no shadows on the Mac, so a floating or sunk part can look right in a preview; this measures it. Before handing a part over, a low-sample Cycles render of the merged scene shows shadows and contact | reads the evaluated `Scene` |
| `layout_get` | the layout the session's blocking describes, as the JSON `layout_check` takes; with `path`, also written there for headless workers. Mesh items tagged `layout.part` (`item.channel name:"tag:layout.part" value:<part>`) are proxies of that part: their world bounds as a box, or with `layout.shape` `cylinder` an upright cylinder. `layout.contacts` holds the part's contacts, `;`-separated (`floor`, `floor y=0.1`, `wall z=-1.35`, `top y=0.55`, `on y=0.55 x=0.85 z=0.12 r=0.03`); `layout.allow` names parts it may reach into, comma-separated. The tags are Item tags, saved with the scene; `layout_check` leaves tagged items out of the part's geometry | reads the evaluated `Scene` |
| `mesh_check` | checks meshes for mistakes without a layout, changing nothing, so an agent can run it after each step: for each shown mesh (or the given `items`, an item covering its children and a Reference item its file), as the view shows it with its Mesh Stack applied, in world space: `closed`, `open_edges`, `nonmanifold_edges` (3+ polygons on an edge, or a flipped polygon), `pieces`, `holes` (handles through a closed solid), `volume` (m³, closed only), `area`, `bounds`, `open_at` (the middle of the first leaking edge), `inside_out` and `issues` in plain words; `meshes` lists only meshes with issues unless `all` is true or `items` is given. `near_misses` lists pairs of meshes closer than `gap` (metres; default 2 % of the smaller mesh's bounding-box diagonal) that neither touch nor overlap, smallest first, with `gap_mm` and the nearest point on each (`near_misses_total` counts them; each list shows at most 50); gaps are measured from each mesh's points to the other's polygons, so two edges passing close mid-span are not seen. Scripts call it as `operandi.mesh_check(items, gap, all)`. The idea follows Bob's per-part checks (github.com/bndrwe/bob, MIT); no code was copied; `uvs: true` adds each mesh's selected UV map: `islands`, and how many polygons are `overlapping`, `flipped`, `zero_area`, `outside_tile` or `without_uvs` | reads the evaluated `Scene` (`geometry/mesh_report.rs`, `geometry/near_miss.rs`) |
| `render_outputs_get` / `render_output_set` | Render Output layers (Add Layer > Special > Render Output): list each output's layer id, name, effect, enable and settings; add one by `effect` (`depth`, `shading_normal`, `geometric_normal`, `segment_id`, `cryptomatte`, `ambient_occlusion` ...; it goes to the top of the tree) or change one by `output` id; `settings` changes only the keys it names (`filename`, `format`, `max_depth`, `remap`, `normalize`, `cryptomatte_type`, `cryptomatte_levels`, `lpe` ...); normals are world space; one undo step | `ShaderTreeEdit::Add`, `Replace`, `SetOutput` |
| `render_settings_get` / `render_settings_set` | render settings: samples, denoise, adaptive threshold (scene, saved, native version 27), render camera resolution, and the Final Color output's exposure, white level, ISO, gamma and tone mapping; one undo step | `SetRenderSettings`, `EditCamera`, `ShaderTreeEdit::SetOutput` |
| `render` / `render_status` | `render`: a final render to a file at a chosen size and sample count; the answer returns the picture as an image (`include_image`, default true; `max_size`, default 1024 px longest side), as `viewport_capture` does. In the app it renders with the scene's renderer. Headless it always waits and writes a `.png` (default a new file in the temporary folder), takes `renderer` (`hydra.storm`: Storm from the bundled Hydra kit, fast and needing no Cycles; `cycles`: needs `--features cycles`; default the scene's), and without a render camera frames every mesh at 960 x 540; it reads only the bundled kits (`OPERANDI_BUNDLED_KITS` or beside the program) and saves only the picture, not the other Render Outputs. A scene with no light and no environment (a new headless scene) renders black; `notes` says so. Storm needs the GPU, so it fails inside a sandbox without GPU access, where Cycles still renders on the CPU. `render_status` (app only) gives progress and the last result, and its picture with `include_image: true` | Render > Render Viewport |
| `undo` / `redo` | `count` steps; refuses more than the stack holds | `Undo` / `Redo` |
| `pymeshop_list` / `pymeshop_get` | every Python Mesh Op (`op:<item>:<op>`, approved, channels, state); one in full: code, channels, error with traceback, printed text, input and result counts; `include_help` adds the scripting contract | reads `Scene`, `Runtime::current`, `Runtime::op_result` |
| `pymeshop_validate` | syntax and sandbox check of a script without running it: issues with lines, `refused`, declared and used channels | `meshop_python::check` |
| `pymeshop_set_code` | check, add declared channels, approve (default), set the code and evaluate: one undo step (adds the op when the mesh has none); answers the outcome. `preset` instead of `code`; `inputs` links other mesh items | `MeshOpCreate`, `MeshOpSet` |
| `pymeshop_channels` / `pymeshop_presets` | set, remove or sync user channels (one undo step); the shipped example scripts | `MeshOpSet`; `meshop_python::presets` |
| `pymeshop_help` | the scripting contract and notes (api, channels, lessons); `note` for one, `query` to search | `operandi-mcp/src/pymeshop_notes/` |

Tool ids reuse the app command line's spellings (`prim.cube`, `poly.extrude`,
`TransformMove`, `edge.slide`, `vert.bevel`...), so a recipe reads like the
command line. `tool_run` parameters are the fields of
`operandi_core::Parameters` (Move `delta` is an offset, Rotate `delta` is
radians, Scale `delta` is factors; Extrude uses `extent`, Bevel `inset` and
`shift`). An unknown parameter or argument is an error rather than being
ignored, so a recipe can't silently run with defaults. The transform
tools' own options go in `transform_options`: `translate`, `rotate` and
`scale` (Transform's part switches), `negative_scale`, `slip_uvs`, and
the stored-only rows (`morph`, `pivot`, `haul`, Radial Align's
`radial_handle`...); an option the tool doesn't have is refused.

`tool_run kit.<kit id>.<tool id>` runs a kit's `[[tool]]` while the kit is
on; `params` holds the tool's own values by key. A kit tool that reacts to
clicks and keys (`events` in its manifest) also takes `events`, a list of
what the pointer and the keyboard do: `{"kind": "press", "position": [x, y,
z]}`, `drag`, `release` and `{"kind": "key", "key": "backspace"}`, with what
the tool reads beside them (`hit`, `handle`, `shift`...). While such a tool
is on, the command `tool.event <tool> {[...]}` sends it the same list.

A kit's `[[falloff]]` goes in `falloffs` by its name, with its values beside
it: `{"type": "falloff.kit.box_falloff.box", "sizeX": 2}`. A choice is its
place in the list or its name.

`tool_run poly.loopSlice` (Loop Slice, #2006) cuts several edge loops
across each ring in one undo step. Its options go in `params.slice` and
start from the tool's Reset values each call: `rings` (`[[a, b], ...]`,
one edge per ring, point indices of the active mesh; default the rings the
selection gives: selected edges, or the rings through selected polygons),
`count` (1-100 evenly spaced loops) or `positions` (each loop's place
across the ring, 0-1), `mode` (`free`, `uniform`, `symmetry`),
`distances` (`[[metres, from_end], ...]` along each ring edge instead of
positions), `slice_selected`, `keep_quads`, `slice_ngon`,
`preserve_curvature`, `tension` (1 = 100 %), `select_new`, `inset`
(metres), `split`, `gap` (metres) and `cap_sections`. With no ring it is
refused, as are rings that cross inside one polygon. Example:
`{"tool": "poly.loopSlice", "params": {"slice": {"rings": [[0, 1]], "count": 3}}}`.
Router profiles aren't reachable from here yet.

`tool_run CurveExtrude` extrudes the selected polygons (or, with no polygon
selected, the selected curves) along a path, one undo step, from the Curve Extrude button's Reset values (Start at Source
on, Cap Start off, Invert on). Its options go in `params.curve_extrude`:
`points` (`[[x, y, z], ...]`, world metres, in order; required), `closed`,
`steps` (default 24), `kind` (`curve`, `bezier`, `b_spline`, `pen`),
`start_control`, `end_control`, `by_length`, `create_curve_polygon`,
`bank` and `twist` (radians), `banks` (Bank Angle, radians, one per point
in order, on top of `bank`; not on Bezier paths), `weights` (B-Spline paths,
one per point, 0 = 0 %), `curve_cage`, `automatic`, `smoothing_angle` (radians),
`align_to_path`, `start_at_source`, `cap_start`, `cap_end`, `invert`,
`size` (the last section's scale) and `corner_scale` (pen paths). Example:
`{"tool": "CurveExtrude", "params": {"curve_extrude": {"points": [[0, 0, 0],
[0, 1, 0], [1, 2, 0]], "steps": 4}}}`.

Every edit returns a short state echo: revision, active mesh counts,
selection (the mode and every mode's own list, in pick order: each mode
keeps its list while another is current), undo and redo depth.

### Painting and other pointer work

`pointer_stroke` drives the viewport as a mouse or pen does, through the
app's real input path, so what it does is what that drag does: paint with
a paint tool on, sculpt, select, drag a handle. `points` are view points
from the view's top-left corner (`[[x, y], ...]`, 1 to 4000), or `world`
points (`[[x, y, z], ...]`, metres) projected through the view's camera;
every point must land inside the view. The first point is pressed, the
last released (one point is a click), one point per frame. `button` is
`left` (default), `right` or `middle`; `modifiers` lists keys held for the
whole stroke (`shift`, `ctrl`, `alt`, `cmd`; `cmd` is Command on macOS).
`pressure` (0-1, one number or one per point) sends the points as a pen's,
recorded as tablet samples, so the Tablet Nozzle and sculpt brushes read
it; without it they are a mouse's, full pressure. `viewport` (index) picks
the view and makes it active. One stroke runs at a time.

A painting session:

```json
{"tool": "primitive_add", "arguments": {"shape": "sphere"}}
{"tool": "view_set", "arguments": {"view": "front", "shading": "texture"}}
{"tool": "app_command", "arguments": {"line": "operandi.paint.addTexture kind:color resolution:1024 color:0,0,0"}}
{"tool": "app_command", "arguments": {"line": "operandi.paint.airbrush"}}
{"tool": "app_command", "arguments": {"line": "operandi.paint.set size:30 fg:1,1,1"}}
{"tool": "pointer_stroke", "arguments": {"world": [[-0.3, 0, 0.45], [0, 0.05, 0.5], [0.3, 0, 0.45]]}}
{"tool": "undo", "arguments": {}}
{"tool": "app_command", "arguments": {"line": "operandi.image.saveAs filename:/tmp/skin.png"}}
```

App command lines that would open a dialog (a bare `operandi.image.new`,
File > Save Image on an unnamed image) are errors: give their values
(`resolution:512 name:Skin`, `filename:/x/skin.png`) instead. Clicking a
lit tool's command again turns the tool off (UIC-24), as its button does.

### Showing the person

`help_point` answers "where is the bevel tool?" on the screen: it opens the
tool bar tab, scrolls to the button and rings it, or puts the menu path in
words on the 3D view. It runs nothing. It answers once it points (`ringed`,
`tool_bar_tab`, `said`), and the ring stays until the person's next click or
key, at most 90 seconds.

With `mark` it rings one exact spot in the 3D view instead: a `polygon`, `edge`
(its two points), `point`, `item` (by name) or `handle` (by the name its tooltip
shows). `marked` says whether the spot was in view; if not, the whole view is
ringed. A spot that isn't there is refused, and for a handle the answer lists the
ones that are. A lesson's step takes the same `mark` beside `"at": "3D View"`.

`lesson` plays an interactive lesson in the Tips window or panel, in a practice
scene of its own. `play` takes `about` (a command with a built-in lesson) or
`lesson` (one you wrote, as
[the lesson README](../crates/operandi-app/assets/lessons/README.md) says).
`status` says how far the person got, so "I'm stuck" is enough for you to help:
`step` is the one to do now (`number`, `text` and `why` as they read them, and
`at` and `mark`, which `help_point` takes), then `steps_done`, `not_so_yet` (what the step
still lacks) and `hint`. Once it is over, it says how the `last` one went.
`stop` closes the practice scene.

A lesson you hand over is checked before any of it runs:

- At most 64 KB, 30 steps and 200 command lines.
- `scene` and `show` take only commands that change the scene as an undo step.
  Files, settings, scripts, macros and a kit's own Python are refused. A step
  may still point at a kit's command.
- Then it is rehearsed: each step's `show` must make its `done` true.

A refusal names the step and the reason. The person sees that AI wrote the
lesson, and it isn't kept. Nothing takes away a lesson they are in the middle
of.

```json
{"tool": "help_point", "arguments": {"command": "Bevel"}}
{"tool": "help_point", "arguments": {"mark": {"handle": "Inset"}}}
{"tool": "lesson", "arguments": {"action": "play", "about": "Bevel"}}
{"tool": "lesson", "arguments": {"action": "status"}}
```

### Units

One rule for every tool and argument: **metres, radians, fractions 0–1**
(1 = 100 %), pixels for picture sizes, kelvins for colour temperature. The
panels show millimetres, degrees and percent for the same values; the
bridge converts where a tool keeps those (Rotate, Transform, Smooth Shift
angle, Arc angle, Tube twist, Chamfer depth, Smoothing). Camera film and
focal length are metres too: `focal_length 0.05` is 50 mm. Shader channels
are named after the Shading panel's rows in snake_case ("Clearcoat Amount"
is `clearcoat_amount`); angles there (Smoothing Angle, Gradient keys on an
angle input) are radians too. `light_set render` takes the panel's Default,
Yes and No (On and Off mean Yes and No).

### Primitive sizes

| Shape | Size setting | Meaning |
|---|---|---|
| cube (`prim.cube`, `primitive_add cube`) | `size [x, y, z]` | **full** edge lengths |
| sphere, cylinder, ellipsoid, capsule | `radius [x, y, z]` or one number | **half** extents (cylinder Y = half the height) |
| cone | `size` or `radius` `[x, y, z]` | **half** extents |
| torus | `ring_radius` | axis to the middle of the tube |
| torus | `cross_section`, `height` | **half** extents of the tube: across the ring (outer radius = ring_radius + cross_section) and along the axis (the torus is 2 × height tall) |
| arc, tube | `radius` (a number) | as named |

**Position.** `position` is the primitive's centre in world space, metres,
for cube, sphere, cylinder, cone (centre of its bounding box), ellipsoid,
torus and capsule; without it the centre is the world origin. The geometry
is built in world space and then put into the active mesh's item space, so
a moved, turned or scaled mesh item still gets the primitive at that world
point (its vertices in `mesh_get` without `world` are item space). The work
plane and action centre are not used. Arc (`center`, `start`, `end`) and
tube (`points`) take world-space points instead.

`sides` is always the count around the axis. `segments` is the count along
the axis: latitude bands for the sphere, rows for the cylinder; the cube's
is `[x, y, z]` (or one number). `tool_run prim.sphere` names it
`radial_segments`. `tool_run prim.*` starts from the segment counts last
used in the app; `primitive_add` always starts from the Reset values.

### Command arguments

`command_help` returns this list; a test keeps it the same as here.

<!-- command-args -->
- **`operandi.command.query`** — Read the commands as JSON. With name, one command in full: name, area, help, usage, example, aliases, args (what a typed line takes: name, type, choices, unit, default, required), json_args (what it takes without a window: name, type, required, help), class (undoable, UI, side effect or quiet), query and headless. Otherwise a list of names; filter keeps the ones in that area or with that word in their name. Commands a kit writes as [[command]] are in it; its [[python.command]] ones are not.
  - `name` (string): One command, by name or alias.
  - `filter` (string): An area (command.list shows them) or part of a name.
- **`tool.event`** — Use a kit's event tool that is on (tool.set starts it) as the pointer and the keyboard would, one event after the other; every answer of the kit is there when the command returns. A press, its drags and its release are one undo step.
  - `tool` (string, required): The tool, as kit.<kit id>.<tool id>.
  - `events` (array, required): Objects with kind (press, drag, release or key) and what the tool reads of: position [x, y, z] (world metres; left out, it is snapped, hit.position or plane), snapped, plane, hit {item, polygon, position, normal}, ray {origin, direction}, screen [x, y], handle (the id of a mark the tool drew), button (left), key (one of the tool's keys), shift, control, alt, command. A press needs its release.
- **`operandi.tool.query`** — Read the open tool as JSON, or null with no tool: name (stays the same when the label is reworded), label, preset (the tool preset's id, or null), armed (waiting for its first click), error (why there is no preview, or null), values (as its Properties hold them; null for a tool with none), falloffs [{type, mix, values}], action_center and symmetry (as operandi.actionCenter.query and operandi.symmetry.query answer). No arguments.
- **`operandi.actionCenter.query`** — Read the Action Center as JSON: name (the menu's name, or null for a mixed pair), center_mode, axis_mode, center [x, y, z] in world metres, axes (the X, Y and Z axes as world directions), and groups [{item, center, axes}], one per piece that moves about its own centre (Local) or per item in Items mode. With a transform tool open these are that tool's; otherwise the ones Move would start with. With nothing to act on, center and axes are null and reason says why. No arguments.
- **`operandi.falloff.weights`** — Read the whole falloff stack's weight for every point of a mesh, in point order, or null with no falloff.
  - `item` (integer): The mesh; the active one when left out.
- **`operandi.symmetry.query`** — Read Symmetry as JSON: on, axis (x, y, z, arbitrary, or null when off), normal and offset (metres; the plane is normal . p = offset in the mesh's own space), work_plane (the plane runs through the work plane's centre), topology and join_at_center (dragged pairs join at the plane). No arguments.
- **`poly.setPart`** — Set the Part tag of the selected polygons.
  - `name` (string, required): Part name.
- **`poly.setSmooth`** — Set the smoothing group of the selected polygons; empty removes it.
  - `name` (string, required): The group's characters, e.g. "AB".
- **`poly.smgp`** — Add or remove smoothing group characters on the selected polygons.
  - `smgp` (string, required): The characters.
  - `mode` (string): "toggle" (default), "set", "add" or "remove".
  - `set` (boolean): Accepted for ported scripts; does nothing.
- **`select.smgp`** — Select polygons by smoothing group.
  - `mode` (string): "set" (default), "add", "remove" or "expand".
  - `smgp` (string): The characters; empty: polygons without a group.
  - `exact` (boolean): Exactly these characters. Default false.
- **`uv.unwrap`** — UV Unwrap of the visible polygons of every selected mesh into the UV map (one-shot for now); unnamed attributes keep the last values. Selected edges are seams in Edges mode only. A closed shape with no seam comes out as one island per polygon.
  - `iter` (integer): 0 keeps the Initial Projection (default 100).
  - `gaps` (number): Relative Gap Size, 0-1 (default 0.2).
  - `matr` (boolean): Segment by Material.
  - `part` (boolean): Segment by Part.
  - `project` (integer|string): 0 planar, 1 cylindrical, 2 spherical, 3 current, 4 groupNormal.
  - `pinning` (integer|string): 0 u, 1 v.
  - `axis` (integer|string): Projection Axis: 0 x, 1 y, 2 z.
  - `angle` (number): Offset Angle in radians.
  - `seal` (boolean): Seal Holes.
  - `layout` (boolean): Update Layout.
  - `mode` (integer|string): 0 conformal (LSCM), 1 angleBased (ABF++), 2 slim (SLIM).
  - `symmetrize` (boolean): Symmetrize (not built yet; must be false).
  - `symmAxis` (integer|string): 0 x, 1 y, 2 z.
  - `symmComp` (integer|string): Mirror Axis: 0 u, 1 v.
  - `name` (string): UV map; made when missing (default Texture).
  - `seam` (integer|string): 0 selectedEdges, 1 seamMap, 2 selectionSet.
  - `seamName` (string): Seam map name (default the one the Seams buttons use, UV Seam at first).
  - `pickName` (string): Edge selection set name.
- **`uv.relax`** — UV Relax of the active mesh's UV map on its visible polygons, one undo step. A polygon selection doesn't limit it; with noEdge false, islands holding a selected edge stay still. Unnamed attributes take the tool's Reset values; iter 0 (the Reset value) changes nothing.
  - `mode` (integer|string): 0 spring, 1 conformal (default), 2 angleBased, 3 adaptive.
  - `iter` (integer): Iterations, the amount of relaxing (default 0: no change).
  - `seal` (boolean): Seal Holes (Conformal and Angle Based only; default false).
  - `boundary` (integer|string): 0 smooth (default), 1 locked, 2 maintain, 3 straighten; not used in Spring mode.
  - `area` (number): Area Weight, 0-1 (Adaptive only; default 0.1).
  - `uniform` (boolean): Uniform Spans (Straighten only; default false).
  - `noEdge` (boolean): Ignore Edge Selection (default true); false holds islands with a selected edge still.
  - `name` (string): UV map (default: the selected one).
- **`operandi.uv.atlas`** — Atlas Unwrap of the active mesh's visible polygons into the UV map: charts of neighbouring polygons whose normals stay within angle of the chart's first, packed into 0-1 at one texel density. One undo step. Unnamed attributes keep the last values.
  - `name` (string): UV map; made when missing (default Texture).
  - `angle` (number): Most a chart bends, radians (default 1.0472, 60°).
  - `gaps` (number): Space around each chart in texels at resolution (default 4).
  - `resolution` (integer): Texture size the gaps are measured at (default 1024).
- **`uv.pack`** — Pack UVs of the UV map; only the selected polygons' islands move when polygons are selected. Every selected mesh that has the map packs into the same square, sized by the meshes' own units (item scale doesn't count). bbox:true packs by each piece's box, much quicker with many pieces. Unnamed attributes keep the last values.
  - `pack` (boolean): Islands may move.
  - `stretch` (boolean): Match each island's UV area to its 3D area first.
  - `orient` (boolean): Islands may rotate.
  - `keepSize` (boolean): Islands keep their size.
  - `direction` (integer|string): 0 horizontal, 1 vertical, 2 auto.
  - `gaps` (number): Gaps, 0-1 (default 0.2).
  - `byPixel` (boolean): Set Gaps by Pixel.
  - `gapsByPixel` (number): Pixel Size (gap in pixels of a 1024 texture).
  - `bbox` (boolean): Based on Bounding Box.
  - `stack` (boolean): Lock Stacked.
  - `region` (integer|string): 0 normalized, 1 nearest, 2 udim, 3 manual, 4 tiles, 5 polygonTag, 6 byItem.
  - `udim` (integer): Target UDIM tile (from 1001).
  - `regionX` (number): Manual region corner U.
  - `regionY` (number): Manual region corner V.
  - `regionW` (number): Manual region width.
  - `regionH` (number): Manual region height.
  - `tileU` (integer): Tiles wide.
  - `tileV` (integer): Tiles high.
  - `polygonTag` (integer|string): 0 material, 1 part, 2 smoothingGroup, 3 selectionSet: the Polygon Tag region's groups.
  - `background` (boolean): Background Constraint: other visible meshes' islands stay put and are packed round.
  - `writeNew` (boolean): Pack UVs to New Map: keep the original map.
  - `newName` (string): The new map's name (with writeNew).
  - `bestrot` (boolean): Find Best Box Rotation.
- **`operandi.uvMap.select`** — Select a UV map of the active mesh (the UV view, the UV tools and Unwrap use it), one undo step.
  - `name` (string): The map's name; left out, no UV map is selected.
- **`operandi.uvMap.rename`** — Rename a UV map of the active mesh, one undo step.
  - `name` (string, required): The map's name now.
  - `newName` (string, required): Its new name.
- **`operandi.uvMap.delete`** — Delete one or several UV maps of the active mesh in one undo step.
  - `name` (string, required): The map's name, or several separated by commas.
- **`operandi.uvMap.copy`** — Copy a whole UV map's values to the UV map clipboard (no undo step).
  - `name` (string, required): The map's name.
- **`operandi.uvMap.paste`** — Replace a UV map's values with the copied map's (same polygons needed), one undo step.
  - `name` (string, required): The map pasted into.
- **`operandi.uv.fit`** — Fit UVs: scale and move the selected UVs (all visible ones with nothing selected) to fill a UDIM tile, one undo step. Unnamed attributes keep the last values.
  - `fit` (string): entire (default), island or polygon.
  - `keepProportion` (boolean): Scale uniformly (default true).
  - `gaps` (number): Margin inside the tile, percent (default 0).
  - `gapsByPixel` (number): The margin in pixels of a 1024 texture instead.
  - `udim` (integer): The tile (default 1001).
- **`operandi.uv.flip`** — Flip U or V: mirror the selected UVs about their bounding-box centre, or each polygon about its own, one undo step.
  - `axis` (string): u (default, left to right) or v (top to bottom).
  - `perPolygon` (boolean): Each polygon about its own centre.
- **`operandi.uv.quickAlign`** — Quick Align (UVT-54): turn each island holding the selection so its first selected edge (or the line between its first two selected points) lies along an axis, one undo step.
  - `mode` (string): auto (default: the nearer axis), horizontal or vertical.
- **`operandi.uv.islandAlign`** — Island Align (UVT-55): move each selected island so their left sides, right sides or centres (u) and bottoms, tops or middles (v) line up, one undo step.
  - `u` (string): min, max, center or unchanged (default).
  - `v` (string): min, max, center or unchanged (default).
- **`operandi.uv.orient`** — Orient Pieces (UVT-56): turn each island in its smallest box (auto), or with its longer side along U (horizontal) or V (vertical), one undo step.
  - `mode` (string): auto (default), horizontal or vertical.
- **`operandi.uv.toOrigin`** — To Origin (UVT-57): move each selected island so its lower-left corner sits on the tile's lower-left corner, one undo step.
  - `udim` (integer): The tile (default 1001).
- **`operandi.uv.texel`** — Texel Density (UVT-58/59): density = Image Size x sqrt(UV area / 3D area). Apply individually or overall, or normalize, one undo step.
  - `action` (string): individually (default), overall or normalize.
  - `imageSize` (number): Texture size in pixels (the panel's value).
  - `density` (number): Target pixels per metre (the panel's value).
  - `worldSpace` (boolean): Item scale counts (the panel's value).
  - `upright` (boolean): Turn islands upright first (Alt).
- **`operandi.uv.sampleTexel`** — Sample selected UV islands at their combined texel density, saving the target density for subsequent applications.
  - `imageSize` (number): Texture size in pixels (the panel's value).
  - `worldSpace` (boolean): Item scale counts (the panel's value).
- **`operandi.uv.realWorldSize`** — Real World Size: scale the selected islands together so one UV unit covers size metres, one undo step.
  - `size` (number): Metres one UV unit stands for (default 1).
  - `worldSpace` (boolean): Item scale counts (default true).
- **`operandi.uv.split`** — Split UVs (UVT-60): split along the selected edges, round a polygon selection, or at selected points, the sides moved apart by distance, one undo step.
  - `size` (string): plain (default, invisibly apart), medium or large.
  - `distance` (number): A custom distance in UV units instead.
- **`operandi.uv.sew`** — Sew UVs (UVT-61): join each selected seam's two sides into one UV position, one undo step.
  - `connect` (string): average (default), selected or unselected.
  - `selectedOnly` (boolean): Keep the unselected side still (Move Selected Only).
- **`operandi.uv.moveSew`** — Move and Sew (UVT-62): move (turn, and scale) whole islands so the selected seam edges line up, then join those edges, one undo step. Edges only; none stay selected.
  - `connect` (string): The island that stays: average (default, both meet halfway), selected (the one the edge was picked on) or unselected.
  - `scale` (boolean): Scale the island to fit (default true).
- **`operandi.uv.selectBorder`** — Select UV Border (UVT-80): select the edges on every island's outline. No arguments.
- **`operandi.uv.selectErrors`** — Select Error UVs (UVT-81): add the polygons that fail any ticked check to the polygon selection, on every selected mesh.
  - `map` (string): The UV map to check (default: the selected one).
  - `cross` (boolean): Overlapping another UV polygon.
  - `self` (boolean): Its own edges cross (a bow tie).
  - `flipped` (boolean): Wound clockwise in UV.
  - `stacked` (boolean): The same UV polygon in the same place as another.
  - `udim` (boolean): Crossing a UDIM tile border.
  - `zero` (boolean): Zero UV area.
- **`operandi.uv.selectUnmapped`** — Select Unmapped (UVT-82): select the polygons with no UVs in the selected map, or the mapped ones with invert.
  - `invert` (boolean): Select the mapped polygons instead.
- **`operandi.uv.copy`** — Copy UVs (UVT-90): the selected polygons' UVs onto the UV clipboard. No arguments.
- **`operandi.uv.cut`** — Cut UVs (UVT-90): copy, then remove the selected polygons' UVs, one undo step. No arguments.
- **`operandi.uv.paste`** — Paste UVs (UVT-91): write the clipboard onto the selected polygons, matched by topology or by selection order, one undo step.
  - `mode` (string): connectivity (default) or selection.
- **`operandi.uv.delete`** — Delete UVs (UVT-93): the selected polygons become unmapped, or every polygon when none is selected. One undo step. No arguments.
- **`operandi.uv.setValue`** — Set UV Value (UVT-94): set U, V or both of the selected UVs, one undo step.
  - `u` (number): The U value.
  - `v` (number): The V value.
- **`operandi.uv.rotatePolygons`** — Rotate Polygon UVs (UVT-95): each selected polygon's corners take the next corner's UV, one undo step. No arguments.
- **`operandi.tangentBasis.create`** — Store the tangent and bitangent of every triangle and quad corner for a UV map on the active meshes, by the MikkTSpace method, in a tangent basis map with the UV map's name; run again to refresh it after an edit. Polygons with 5 or more sides get no values. One undo step.
  - `uvMap` (string): The UV map; left out, every UV map gets one.
- **`operandi.uv.straighten`** — Straighten UV edges (STR-01..08): each open chain of selected edges in UV space goes onto the line between its ends, one undo step; loops and branches stay.
  - `align` (boolean): Auto Align: the line runs along U or V (default true).
  - `keepLength` (boolean): Keep Length: the chain keeps its UV length (default false).
  - `equal` (boolean): Equidistant Distribution: equal spacing (default false).
- **`operandi.uv.mergeMaps`** — Merge UV Maps (UVT-96): fill the first map from the others where it has no UVs, then delete the others, one undo step.
  - `names` (string): The maps, comma separated, the target first.
- **`operandi.uv.seam`** — UV seam maps (UVT-100/101, UVS-1 §1.6): add the selected edges (all with none selected), clear them, select the map's edges, delete the map, or mark the Conditional Loop from the selected edges, one undo step.
  - `action` (string): add (default), clear, select, delete, marker, or use (pick the map the buttons use).
  - `name` (string): The seam map (default: the one in use, UV Seam to start).
- **`operandi.uv.symmetry`** — The UV Symmetry layer (UVT-70): in a UV view, an edit to a UV is copied, mirrored, to its partner across the line.
  - `axis` (string): off (default), u or v.
  - `center` (number): The line's position (default 0.5, the last used).
- **`operandi.uv.symmetryCenter`** — Center (UVT-70): UVs on the UV symmetry line land on it, and one point's UVs there become one, one undo step. No arguments.
- **`operandi.uv.symmetrize`** — Symmetrize (UVT-71): each polygon on the target side gets its 3D mirror partner's UVs, mirrored across the UV symmetry line, one undo step.
  - `axis` (string): The 3D mirror axis: x (default), y or z.
  - `positiveToNegative` (boolean): Copy from the + side to the - side (default true).
  - `mirror` (string): The UV axis mirrored: u (default) or v.
- **`operandi.uv.selectTile`** — Select UVs in the Region (UVT-113): select the polygons whose UVs lie wholly inside the UDIM tile.
  - `udim` (integer): The tile (default 1001).
- **`operandi.uv.nudgeTile`** — Move the selected islands whole tiles over (UVT-113 arrows), one undo step.
  - `u` (integer): Tiles right (negative left).
  - `v` (integer): Tiles up (negative down).
- **`operandi.uv.export`** — Export UVs to SVG or EPS (UVT-120): the current map's edges, the 0-1 tile size units square, V up.
  - `filename` (string): Where to write it.
  - `format` (string): svg (default) or eps.
  - `size` (number): The drawing's width and height (default 1024).
- **`operandi.uv.toMesh`** — Convert UVs to Mesh (UVT-120): a new mesh with a point per UV position (U to X, V to Y) and a polygon per mapped polygon, one undo step. No arguments.
- **`operandi.uv.transfer`** — Transfer UVs (UVT-92): the primary active mesh's current map onto every other active mesh with the same polygons, one undo step. No arguments.
- **`operandi.uv.mirror`** — Mirror the selected UVs across the line axis = center, one undo step.
  - `axis` (string): u (default) or v.
  - `center` (number): The line's position (default 0.5, the last used).
- **`operandi.uv.align`** — Align UVs: set the selected UVs' U (left, right) or V (up, down) to one value of their bounding box, one undo step.
  - `direction` (string): up, down, left or right.
  - `alignTo` (string): low, average, center or high (default the direction's far side).
  - `perRow` (boolean): Each run of connected selected edges on its own.
- **`mesh.retopo`** — Automatic Retopology: rebuilds the active mesh as even quads that follow its shape (QuadriFlow); unnamed attributes keep the last values.
  - `countMode` (string): number or percent (polyTargetNum or polyTargetPct).
  - `polyTargetNum` (integer): About how many quads (default 5000).
  - `polyTargetPct` (number): About this share of the polygon count, 0-10 (default 0.25).
  - `creaseAngle` (number): Radians; new edges follow sharper creases, 0 is off (default 0).
  - `boundaryAlign` (boolean): New edges follow open borders (default true).
  - `vertNormals` (boolean): Smooth shade the result (default true).
  - `newMesh` (boolean): Put the result in a new mesh item (default false).
  - `seed` (integer): Operandi only: random start; the same seed gives the same quads.
- **`sculpt.remesh`** — Voxel Remesh: rebuilds the active mesh as an even quad skin on a voxel grid; joins overlaps and closes holes. Unnamed attributes keep the last values.
  - `density` (number): 0-1, higher is finer (default 0.5).
  - `voxelSize` (number): Operandi only: voxel size in metres; above 0 it replaces density.
  - `keepMaps` (boolean): Operandi only: weight and colour maps carry over (default true).
  - `vertNormals` (boolean): Operandi only: smooth shade the result (default true).
- **`operandi.multires.subdivide`** — Add a multiresolution level above the top one (Catmull-Clark) and step to it; the first one makes the mesh multiresolution, with its current shape as the base. One undo step.
  - `levels` (integer): How many levels to add at once (default 1).
  - `item` (integer): The mesh item (default the active one).
- **`operandi.multires.level`** — Step a multiresolution mesh to level (0 = base), or step:up / step:down. Detail sculpted at higher levels rides along on changes made at lower ones. One undo step.
  - `level` (integer): The level to show, 0 (the base) up to the top.
  - `step` (string): up or down, instead of level.
  - `item` (integer): The mesh item (default the active one).
- **`operandi.multires.deleteHigher`** — Delete the multiresolution levels above the current one (at the base, the mesh becomes plain again). One undo step.
  - `item` (integer): The mesh item (default the active one).
- **`operandi.multires.apply`** — Keep the mesh as it is at its current level as a plain mesh, dropping the base and the other levels. One undo step.
  - `item` (integer): The mesh item (default the active one).
- **`operandi.multires.off`** — Go back to a multiresolution mesh's base as a plain mesh, dropping every level and the detail sculpted on it (operandi.multires.apply keeps the current shape instead). One undo step.
  - `item` (integer): The mesh item (default the active one).
- **`operandi.multires.query`** — Read a mesh's multiresolution state as JSON: multiresolution (bool), level, levels, polygons per level (base first) and in_step (false once the mesh's polygons changed under it).
  - `item` (integer): The mesh item (default the active one).
- **`operandi.bake.curvature`** — Bake the active mesh's Curvature map into its UV layout and write it as a 16-bit greyscale PNG: convex edges light, cavities dark, flat 50 % grey. The scene doesn't change.
  - `filename` (string, required): The .png to write.
  - `size` (integer): Width and height in pixels, 16-16384 (default 1024).
  - `padding` (integer): Pixels of padding around each UV island (default 16).
  - `fill` (boolean): Fill the rest of the image smoothly (default true).
  - `uvMap` (string): UV map baked into (default the mesh's Texture map).
  - `rays` (integer): Rays per pixel, 1-1024 (default 32).
  - `radius` (number): Sampling radius as a share of the mesh's size (default 0.001).
- **`operandi.bake.thickness`** — Bake the active mesh's Thickness map into its UV layout and write it as a 16-bit greyscale PNG: thin parts dark, thick parts light. The scene doesn't change.
  - `filename` (string, required): The .png to write.
  - `size` (integer): Width and height in pixels, 16-16384 (default 1024).
  - `padding` (integer): Pixels of padding around each UV island (default 16).
  - `fill` (boolean): Fill the rest of the image smoothly (default true).
  - `uvMap` (string): UV map baked into (default the mesh's Texture map).
  - `rays` (integer): Rays per pixel, 1-1024 (default 64).
  - `distance` (number): Longest distance measured, as a share of the mesh's size (default 0.1).
- **`operandi.bake.padImage`** — Pad a PNG texture around the active mesh's UV islands (seam padding), writing output or the file itself. The scene doesn't change.
  - `filename` (string, required): The .png to pad.
  - `output` (string): Where to write the result (default: replace filename).
  - `padding` (integer): Pixels of padding (default 16).
  - `uvMap` (string): UV map whose islands are used (default the mesh's Texture map).
- **`operandi.remesh`** — Remesh Blocks, Smooth or Sharp: rebuilds the active mesh on an octree-sized grid. Unnamed attributes keep the last values.
  - `mode` (string): blocks, smooth or sharp (default smooth).
  - `depth` (integer): Octree Depth 2-12 (default 6).
  - `scale` (number): How much of the octree the mesh fills, 0-1 (default 0.9).
  - `sharpness` (number): Sharp mode: higher keeps more edges sharp (default 1).
  - `removeDisconnected` (boolean): Drop small loose pieces (default false).
  - `threshold` (number): With removeDisconnected: smallest piece kept, as a share of the biggest, 0-1 (default 1).
  - `vertNormals` (boolean): Smooth shade the result (default true).
- **`poly.boolean`** — Boolean of the active mesh with its drivers (BOOL-25), which are untouched; unionAll joins the mesh's own overlapping pieces instead, and every other selected mesh, into the one picked first.
  - `mode` (integer|string): 0 union (default), 1 intersect, 2 subtract, 3 add, 4 unionAll (no driver).
  - `cutmesh` (integer|string): Drivers: 0 background (default: visible unselected meshes), 1 lastSelected (the selected pieces of the active mesh), 2 item.
  - `item` (integer): Driver item id for cutmesh item (a group drives with its meshes).
  - `children` (boolean): Add the drivers' child meshes; default false.
  - `closeHoles` (boolean): Where a mesh isn't a closed solid: join its points, drop doubled polygons, turn flipped ones and close its holes, then cut. The drivers stay untouched. Default false.
- **`poly.solidDrill`** — Solid Drill: cut the active mesh's polygons with a closed driver (DRILL-06); no driver faces are added.
  - `mode` (integer|string, required): 0 core, 1 tunnel, 2 stencil, 3 slice (or the word).
  - `material` (string): Stencil's material for the inside pieces; default Stencil, created if missing.
  - `cutmesh` (integer|string): Drivers: 0 background (default), 1 lastSelected, 2 item.
  - `item` (integer): Driver item id for cutmesh item.
  - `children` (boolean): Add the drivers' child meshes; default false.
- **`poly.drill`** — Axis Drill: cut the active mesh's polygons with the driver outline's prism along an axis (DRILL-06).
  - `mode` (integer|string, required): 0 core, 1 tunnel, 2 stencil, 3 slice (or the word).
  - `axis` (integer|string, required): 0 x, 1 y, 2 z (or the letter).
  - `material` (string): Stencil's material for the inside pieces; default Stencil, created if missing.
  - `cutmesh` (integer|string): Drivers: 0 background (default), 1 lastSelected, 2 item.
  - `item` (integer): Driver item id for cutmesh item.
  - `children` (boolean): Add the drivers' child meshes; default false.
- **`poly.setMaterial`** — Set the material tag of the selected polygons (a new material when the name is new).
  - `name` (string, required): Material name.
- **`poly.unify`** — Remove polygons that duplicate another (same points, either winding), keeping the lowest of each group; one undo step.
  - `force` (boolean): Also remove duplicates whose tags or corner data differ (default false).
- **`mesh.cleanup`** — Mesh Cleanup: run the checked operations on the selected polygons (the whole active mesh when none), one undo step (BRQ-60). Each switch not given takes the dialog's Reset value, on; all off is refused.
  - `floatingVertex` (boolean): Remove Floating Vertices (default true).
  - `onePointPolygon` (boolean): Remove 1 Point Polygons (default true).
  - `twoPointPolygon` (boolean): Remove 2 Point Polygons (default true).
  - `dupPointPolygon` (boolean): Fix Duplicate Points in Polygons (default true).
  - `colinear` (boolean): Remove Colinear Vertices (default true).
  - `faceNormal` (boolean): Make Face Normals Consistent (default true).
  - `mergeVertex` (boolean): Merge Overlapping Vertices (default true).
  - `mergeDisco` (boolean): Merge Discontinuous UVs (default true).
  - `unifyPolygon` (boolean): Unify Polygons (default true).
  - `forceUnify` (boolean): Force Unify (default true).
  - `removeDiscoWeight` (boolean): Remove Discontinuous Weights (default true).
  - `fixGaps` (boolean): Fix Gaps (default true).
- **`chamfer.edit`** — Chamfer Edit once on the selected polygons; one undo step. Options not given take the Reset values.
  - `offset` (number): Metres (default 0).
  - `segments` (integer): Default 1.
  - `sourceSegs` (integer): Default 1.
  - `depth` (number): Factor, 1 = 100 % (default 1).
  - `mode` (string): inset (default) or width: what Offset changes.
  - `absSize` (boolean): Absolute Size: Offset is the inset itself, not a change to it (default false).
  - `swapSide` (boolean): Swap Side: the strip runs the other way; Offset moves its open ends (default false).
  - `reverseX` (boolean): Reverse Direction; no effect without a profile (default false).
  - `reverseY` (boolean): Reverse Depth; no effect without a profile (default false).
- **`poly.haul`** — Poly Haul once on the selected polygons; one undo step.
  - `offset` (number, required): Metres.
- **`@ppi_flatten_ngons.py`** — Flatten the selected polygons of more than four sides. No arguments.
- **`operandi.mesh.fixBlackDots`** — Fix Black Dots (MT2): every pair of polygons sharing two or more edges in a row (inner points used by those two only) becomes one polygon; the inner points are kept unused and selected with the run's ends, Vertex mode, one undo step. 'No black dots found.' when there are none. No arguments.
- **`operandi.mesh.setData`** — Set Mesh Data (K9): sets a mesh item's points (a list of [x, y, z] in item space, metres) and, when polygons is given, its polygons (lists of point indices; the mesh is rebuilt and its UV maps, vertex maps and component selection go). Points alone must keep the point count. New polygons on a mesh that is all Subdivision Surfaces or all Catmull-Clark stay that kind unless kinds is given. Per-polygon data comes in the same step: materials, parts, kinds and uvs (one entry per polygon), and the point maps weights, colors, morphs and creases, in the shapes a Python Mesh Op uses; each one given replaces the mesh's own. One undo step; a bad mesh is refused and nothing changes.
  - `item` (integer): Mesh item id; default the active item.
  - `points` (array, required): Points as [x, y, z] lists.
  - `polygons` (array): Polygons as lists of point indices.
  - `materials` (array): Per polygon: its material tag, or null for the default (the first old polygon's material, else Default).
  - `parts` (array): Per polygon: its part name, or null for none.
  - `kinds` (array): Per polygon: face, subdiv, catmull_clark, patch, line, curve, bspline or bezier (the line kinds also closed_...).
  - `uvs` (object): UV maps: {map name: per polygon [per corner [u, v] or null] or null}; each map given replaces the mesh's map of that name.
  - `weights` (object): Weight maps: {map name: {point index: weight}}.
  - `colors` (object): Colour maps: {map name: {point index: [r, g, b] or [r, g, b, a]}}.
  - `morphs` (object): Relative morph maps: {map name: {point index: [dx, dy, dz]}}.
  - `creases` (array): Subdivision creases: [[a, b, weight], ...] by point index.
- **`operandi.edge.zip`** — Edge Zip (MT3): each selected edge needs a quad on each side; its points and the points across those quads weld at their average, the quads collapse, one undo step, nothing selected afterwards. No arguments.
- **`operandi.poly.diagonalRedirect`** — Diagonal Re-Direct (MT4): two selected quads touching at one corner split along the diagonal through it; each side quad off the border gets a centre point and is rebuilt so the diagonal is an edge loop, one undo step. No arguments.
- **`poly.split`** — Split polygons between consecutive selected vertices in Vertex mode. No arguments.
- **`poly.quadruple`** — Turn selected triangle pairs into quads. No arguments.
- **`poly.spinQuads`** — Spin the edge shared by two selected quads. No arguments.
- **`poly.align`** — Make the selected polygons face the same way as the first. No arguments.
- **`poly.triple`** — Triangulate the selected polygons. No arguments.
- **`poly.flip`** — Flip the selected polygons' facing. No arguments.
- **`poly.remove`** — Remove the selected polygons. No arguments.
- **`poly.merge`** — Merge the selected polygons into one. No arguments.
- **`poly.collapse`** — Collapse each selected polygon to a point. No arguments.
- **`poly.make`** — Make a polygon or curve from the selected vertices, in selection order. Selected edges always make what auto makes.
  - `type` (string): auto (default), face, subdiv, psubdiv (Catmull-Clark), curve, bezier or line (Polyline).
  - `close` (boolean): Close a curve or line (default false).
- **`poly.makeCurveOpen`** — Make an open Curve through the selected vertices in selection order; Polygon mode with the curve selected after. No arguments.
- **`poly.makeCurveClosed`** — Make a closed Curve through the selected vertices in selection order; Polygon mode with the curve selected after. No arguments.
- **`poly.makeCurveFill`** — Add a Curve Fill polygon to each selected closed curve. No arguments.
- **`curve.winding`** — Align the selected curves' winding: counter-clockwise seen from the automatic axis (clockwise with reverse).
  - `merge` (boolean): Join open curves that share end points first (default true).
  - `reverse` (boolean): Wind the other way (default false).
- **`operandi.uv.rectangle`** — UV Rectangle on the selected polygons (all when none): each island that is a full grid of quads becomes a grid of rectangles.
  - `name` (string): UV map (default Texture).
  - `pack` (boolean): Pack the islands into 0..1 after (default false).
  - `gaps` (number): Pack gap, 0-1 (default 0.2).
  - `uniformX` (boolean): Equal spans along U (default false).
  - `uniformY` (boolean): Equal spans along V (default false).
  - `orient` (boolean): Line each island up with U (default false).
- **`operandi.dicer`** — Dicer: cut the active (closed) mesh with random planes into closed chunks; the same seed gives the same chunks.
  - `seed` (integer): Random Seed (default 40).
  - `planes` (integer): Max. Cutting Planes, 1-16 (default 6).
  - `gap` (number): Space between chunks (default 0.001).
  - `innerMaterial` (string): Material of the new inside faces.
  - `scaleX` (number): Fragment Scale X (default 1).
  - `scaleY` (number): Fragment Scale Y (default 1).
  - `scaleZ` (number): Fragment Scale Z (default 1).
- **`operandi.vertMap.transfer`** — Transfer Vertex Map from the first shown background mesh to the active mesh's selected points (all when none), sampling the source surface (values interpolate across its polygons).
  - `source` (string): The map's name (Position needs none).
  - `type` (string): position, weight, uv, morph, rgb or rgba (default position).
  - `space` (string): world (the items' placements count, default) or local (GO-33).
  - `method` (string): distance (nearest spot, default) or raycast (along each point's normal; misses get no value, GO-34).
- **`vert.set`** — Set Position: give every selected point (or the points of the selected edges or polygons) one coordinate; one undo step.
  - `axis` (string, required): x, y or z.
  - `value` (number, required): Metres.
  - `workPlane` (boolean): Along the work plane's axis from its centre (default false).
  - `worldSpace` (boolean): A world coordinate (default false).
- **`poly.subdivide`** — Subdivide the selected polygons (all when none), one undo step (BRQ-10). Options not given take the Subdivide dialog's Reset values (Catmull-Clark, fractal 0, max angle 89.5°, Smooth All), not the last used.
  - `type` (string): Method: "ccsds" (Catmull-Clark, the default; the SDS Subdivide button), "flat" (Faceted), "smooth", "sds" (the dialog's SDS Subdivide) or "loop" (Loop, triangles only).
  - `fractal` (number): Fractal, 0-1 (default 0).
  - `maxangle` (number): Max Smoothing Angle, radians (default 89.5°).
  - `linear` (boolean): Linear UVs (default false).
  - `bound` (string): Boundary rule (Catmull-Clark): "smooth" (Smooth All, default), "crease" (Crease All) or "creaseEdges".
  - `noEdgeWeight` (boolean): Ignore edge weights (default false).
  - `iterations` (integer): How many times to subdivide, 1-8 (default 1; an Operandi extra: the button's repeat count).
- **`poly.unsubdiv`** — UnSubdivide: merge groups of four quads back into one, one undo step (BRQ-10). Options not given take the dialog's Reset values (iteration 1, uv and material hints on).
  - `iteration` (integer): Iterations, 0-16 (default 1).
  - `flat` (boolean): Flat (default false).
  - `uv` (boolean): UV hint (default true).
  - `material` (boolean): Material hint (default true).
  - `part` (boolean): Part hint (default false).
  - `smoothingGroup` (boolean): Smoothing group hint (default false).
  - `selectionSet` (boolean): Selection set hint (default false).
  - `selectionSetName` (string): The selection set the hint reads.
- **`scale.absolute`** — Absolute Scaling: scale the selection (or the active mesh) to typed sizes, one undo step. mode grab only reads: it answers the selection's size and changes nothing. Values not given take the Absolute Scaling window's defaults (0 sizes leave that axis alone, centre Center).
  - `mode` (string, required): "grab", "uniform", "explicit" or "reference".
  - `absolute_size_uniform` (number): uniform: the length, metres, the Uniform Axis becomes.
  - `absolute_size_uniform_pref` (string): Uniform Axis: "longestAxis" (default), "x", "y" or "z".
  - `orient_to_selection` (boolean): Measure along the selection's own sides; default false.
  - `absolute_size_x` (number): explicit / reference: X size, metres (0 leaves X alone).
  - `absolute_size_y` (number): explicit / reference: Y size, metres (0 leaves Y alone).
  - `absolute_size_z` (number): explicit / reference: Z size, metres (0 leaves Z alone).
  - `absolute_size_center_x` (string): What stays put along X: "center" (default), "high", "low" or "origin" (the item's origin).
  - `absolute_size_center_y` (string): Along Y: "center", "high", "low" or "origin".
  - `absolute_size_center_z` (string): Along Z: "center", "high", "low" or "origin".
- **`vert.center`** — Center: move the selected points, edges or polygons (the whole mesh when none) so their bounding-box centre is 0 on the given axes of the fixed work plane or world, one undo step (BRQ-10).
  - `axis` (string, required): "all", "x", "y", "z", "xy", "yz" or "zx".
- **`poly.freeze`** — Freeze curves and subdivision surfaces of the active mesh into plain polygons (the selected polygons in Polygon mode, else all), one undo step. Arguments not given keep the last Freeze's values (defaults: faces, tess true, fixed true, 5°). Never opens the dialog here.
  - `face` (string): Curves become 0 / "faces", 1 / "polylines" or 2 / "twoPointPolygons" (2 is Operandi's).
  - `tess` (boolean): Freeze subdivision surfaces too (Tessellation); default true.
  - `fixed` (boolean): Fixed spans per curve segment; false uses cangle instead.
  - `cangle` (number): Curve Refinement Angle, radians (above 0, at most π), used when fixed is false.
  - `drill` (boolean): Accepted and ignored (not built yet).
  - `axis` (integer): Accepted and ignored (not built yet).
  - `disp` (boolean): Accepted and ignored (not built yet).
  - `deform` (boolean): Accepted and ignored (not built yet).
  - `morphSave` (boolean): Accepted and ignored (not built yet).
  - `morphName` (string): Accepted and ignored (not built yet).
- **`edge.addLoop`** — Add an edge loop across the edge a–b.
  - `a` (integer, required): Edge start vertex index.
  - `b` (integer, required): Edge end vertex index.
  - `t` (number, required): Position along a→b, 0–1.
- **`edge.addPoint`** — Add a point on the edge a–b.
  - `a` (integer, required): Edge start vertex index.
  - `b` (integer, required): Edge end vertex index.
  - `t` (number, required): Position along a→b, 0–1.
- **`edge.growQuads`** — Grow quads from the selected boundary edges, along their side edges.
  - `auto` (boolean): Auto Offset: each point goes as far as its own side edge is long (true, default) or by offset (false).
  - `offset` (number): How far to grow in metres with auto false (default 0; below 0 counts as 0).
- **`edge.fillQuads`** — Fill the hole bounded by the selected edges with quads.
  - `grid` (boolean): Grid Pattern: an even grid that may add points (true), or only the border's own points (false, default).
- **`edge.split`** — Split the mesh along the selected edges.
  - `caps` (boolean): Cap Sections: close both sides of a closed loop with a polygon (default false).
  - `gap` (number): Distance between the two sides, in metres (default 0).
- **`hardedge.select`** — Select the edges marked hard with hardedge.set, or with type soft every edge that isn't, on every selected mesh. Switches to Edges mode. One undo step.
  - `type` (string): hard (default) or soft.
  - `mode` (string): set (default) replaces the edge selection; add or remove changes it.
- **`hardedge.set`** — Mark edges hard or soft on every selected mesh, one undo step. Smooth shading breaks at hard edges with no normal map needed; a vertex normal map wins over them. Edges mode: the selected edges. Vertices mode: every edge touching a selected point. Polygons mode: the selection's outline goes hard (or soft) and the edges inside go soft, leaving the mesh's own border alone. Nothing selected, or Items mode: every edge; in Polygons mode with nothing selected every polygon counts, so every inside edge goes soft.
  - `type` (string): hard (default) or soft.
  - `mode` (string): Which edges: default or auto, by the selection as described.
- **`edge.spinQuads`** — Spin the selected edges. No arguments.
- **`edge.join`** — Join the selected edges in pairs, by selection order from the last one back.
  - `average` (boolean): At their average position (true) or not (false, default).
- **`edge.collapse`** — Collapse the selected edges. No arguments.
- **`edge.remove`** — Remove the selected edges. No arguments.
- **`edge.unbevel`** — Undo a bevel on the selected edges. No arguments.
- **`edge.subdivide`** — Subdivide the selected edges.
  - `count` (integer): New points per edge; omit for the plain one-cut Subdivide.
  - `percent` (number): With count 1: where the point goes along the edge, 0–1 (0.5 = middle).
- **`vert.new`** — Add a vertex to the active mesh.
  - `position` ([x, y, z]): Item-space position, metres (or give x, y and z).
  - `x` (number): Metres, with y and z.
  - `y` (number): Metres.
  - `z` (number): Metres.
- **`vert.split`** — Split the selected vertices. No arguments.
- **`vert.splitEdge`** — Split the edges at the selected vertices. No arguments.
- **`vert.align`** — Align the selected vertices.
  - `axes` ([bool, bool, bool]): Which of X, Y, Z to align; default all.
  - `uniform` (boolean): Uniform spacing; default false.
- **`vert.merge`** — Merge selected vertices closer than a distance.
  - `range` (string): "fixed" merges within dist; "auto" only coincident points. Left out: dist decides.
  - `dist` (number): Metres; default 0 (coincident only).
  - `keep` (boolean): Keep 1-point polygons (default false).
- **`vert.join`** — Join the selected vertices into one.
  - `average` (boolean): At their average position (true) or the first (false, default).
- **`vert.collapse`** — Collapse the selected vertices. No arguments.
- **`vert.remove`** — Remove the selected vertices from their polygons; a polygon left with fewer than three corners is deleted, and unselected points stay. No arguments.
- **`vert.removeEdge`** — Remove the selected vertices, keeping polygons. No arguments.
- **`delete`** — Delete the selection of the current mode: points take their polygons, edges dissolve, polygons go; unused points go too; items are deleted (the Delete and Backspace keys). No arguments.
- **`vert.weld`** — Weld vertices onto a target vertex.
  - `sources` (array of integers, required): Vertex indices to weld.
  - `target` (integer, required): Vertex index they move to.
- **`item.create`** — Add an item from the Items list's Add menu (camera, a light, a mesh...), alone selected. Without parent it goes to the top level, whatever is selected.
  - `type` (string, required): Item type key; see the `types` list in command_help item.create.
  - `parent` (string): An item id: the new item becomes its last child (local transform at the parent's origin). "root": at the end of the scene root. Left out: at the top level, after the top-level item the selection is in (at the end over the MCP bridge).
- **`operandi.kit.edit`** — Replay an owned kit edit plan on explicit item IDs. No running kit is required.
  - `plan` (object, required): Edit plan containing an operations array.
- **`item.pattern`** — Select, unselect or hide the items whose names match a pattern (Items list header).
  - `action` (string, required): "select", "unselect" or "hide".
  - `pattern` (string): Name pattern with * and ? wildcards; default "*".
  - `limit_to_children` (boolean): Only descendants of the selected items; default false.
- **`operandi.groups.borders`** — Select the edges between the polygon groups kept in an item tag (polygon_groups.rs).
  - `tag` (string, required): The item tag holding the groups (for example PLFG).
  - `item` (integer): The mesh item (default the active item).
  - `angle` (number): Degrees: only borders where the groups meet at more than this, their edges' bends averaged by length (default 0: every border).
- **`operandi.groups.parts`** — Set every polygon's Part tag to its group (prefix + group number), one undo step.
  - `tag` (string, required): The item tag holding the groups.
  - `item` (integer): The mesh item (default the active item).
  - `prefix` (string): Part name before the group number (default "Face ").
- **`operandi.groups.select`** — Select every polygon of the groups the selected polygons belong to; fillets:true adds the fillets next to them (a bent group between two or more others, angle: degrees of bend at least, default 5; ratio: its area at most this share of its largest neighbour's, default 0.06), again until none is left.
  - `tag` (string, required): The item tag holding the groups.
  - `item` (integer): The mesh item (default the active item).
  - `fillets` (boolean): Add the fillets next to the faces.
  - `angle` (number): With fillets: the least bend, degrees (default 5).
  - `ratio` (number): With fillets: the largest area share of a neighbour (default 0.06).
- **`operandi.groups.sets`** — Make one polygon selection set per group (prefix + group number), one undo step; at most 1024 sets.
  - `tag` (string, required): The item tag holding the groups.
  - `item` (integer): The mesh item (default the active item).
  - `prefix` (string): Set name before the group number (default "Face ").
- **`operandi.item.list`** — Read the items as JSON: id, name, kind (mesh, groupLocator, locator, camera, light, backdrop, environment, kit), parent, visible, tags {type: value} and groups (the item groups it is in, by name), in Items-list order. tag keeps the items that have a tag of that type; value also its value.
  - `tag` (string): Only items with a tag of this type.
  - `value` (string): With tag: only items whose tag has this value.
- **`operandi.scene.raycast`** — Read what a ray hits as JSON, or null: item, face, distance (metres), position and normal (world). It tests the polygons of the visible meshes as modelled: not a Mesh Stack's or a subdivision's result, and hidden polygons don't stop it.
  - `origin` ([x, y, z], required): Where the ray starts, world metres.
  - `direction` ([x, y, z], required): Which way it goes (any length).
  - `near` (number): Skip hits nearer than this, metres; default 0.
  - `far` (number): Skip hits farther than this, metres; default no limit.
  - `items` (array of integers): Test only these items.
- **`operandi.scene.snapshot`** — Read the evaluated scene as JSON (kit API 2, docs/KITS.md): time {current, fps, start, end} (seconds), render {width, height, samples}, camera {world rows, fov (horizontal degrees), projection, lens_shift, focus_distance, dof, aperture_radius}, materials {tag: values, image files and OSL texture shaders (albedo_osl, roughness_osl, metallic_osl, specular_osl, opacity_osl, bump_osl) for inputs that change across a surface}, environment {image, intensity} or {kind, zenith, sky, ground, nadir, horizon, sky_exponent, ground_exponent, sun, sun_light, haze, disc_size, disc_color, disc_in_scatter, sky_gamma, clamp_sky_brightness, ground_albedo, intensity, visible_to_camera} or null, lights [{id, name, kind, world, intensity, color, shadows, sizes and angles}], scatters [{id, replicator, source, count, revision, matrices}], outputs [{id, name, effect, max_depth, occlusion_range, cryptomatte, filename, format}], meshes [{id, name, parent, visible, world, revision, instance_of, render {camera, shadows, reflection, refraction}}]. It reads the scene renders read (mesh stacks, animation at the current time). geometry adds points, polygons, tags, uvs and normals (per polygon corner) for those meshes. maps:all (or map names) adds maps [{name, kind (uv, weight, color), domain (point or corner), values (null where unset), selected (UV maps)}] to those meshes, in the mesh's vertex map order, following the render subdivision; maps it can't send are listed in notes [{name, kind, reason}]. matrices: none (or scatter ids) leaves the copies' rows out of the other scatters, so a bridge that polls asks for them only when a scatter's revision changed. lxo:true adds the records an LXO import kept for kits. transforms:true answers only where things are, without evaluating materials, geometry or the environment: camera, lights and meshes {id, visible, world}, cheap enough for every tick.
  - `geometry` (string): Mesh item ids, comma-separated, or all: their evaluated geometry too.
  - `maps` (string): all, or vertex map names, comma-separated: the geometry meshes' vertex maps too, in their map order (uv, weight, color; per point or corner; null where unset).
  - `time` (number): Seconds: the scene at that moment (posed and evaluated) rather than the current time; the document doesn't move.
  - `matrices` (string): Which scatters carry their copies' world rows: all (default), none, or scatter ids ("<replicator>|<source>"), comma-separated.
  - `lxo` (boolean): Also the records an LXO import kept for kits (plug-in materials, node graphs and settings): lxo {source, items [{id, kind, name, item, channels, links, channel_links, gradients, keys}]}.
  - `job` (string): The id in a kit render job's job.json: the scene as it was when that frame started, whatever changed since (only while it renders).
  - `transforms` (boolean): Only where things are: camera, lights and meshes {id, visible, world}, without evaluating materials, geometry or the environment.
- **`operandi.itemGroup.add`** — Add items to an item group by name (item_query.rs), making it when missing, as the Groups panel does.
  - `name` (string, required): The item group's name.
  - `items` (string): Item ids, comma-separated (default the selected items).
- **`operandi.itemGroup.remove`** — Remove items from an item group by name (item_query.rs).
  - `name` (string, required): The item group's name.
  - `items` (string): Item ids, comma-separated (default the selected items).
- **`operandi.scene.sample`** — Read items over a frame range as JSON (kit API 2): fps, start, end, step, render {width, height}, render_camera, items [{id, name, kind, parent, frames [{frame, world rows, visible, camera {projection, width, height, focal_length_mm, film_width_mm, film_height_mm, film_fit, fov_h, fov_v (degrees, after Film Fit), lens_shift, focus_distance, f_stop, dof, ortho_width}, light {kind, intensity, color, shadows, cone_angle, soft_edge, radius}}]}]. Each frame is posed by keys and the rig; mesh stacks aren't evaluated.
  - `items` (string, required): Item ids, comma-separated.
  - `start` (number): First frame (default the scene's start).
  - `end` (number): Last frame (default the scene's end).
  - `step` (number): Frames between samples (default 1).
- **`mesh.new`** — Add an empty mesh item and make it active.
  - `name` (string): Name for the new mesh; default "Mesh" (numbered when taken).
- **`select.item`** — Make an item the active (selected) item (the map's Select Item; was item.select, still accepted). Doesn't change the component mode; the select tool's item argument does the same in any mode.
  - `item` (item reference): Item id; omit to clear the item selection. op:<item>:<op> selects a Mesh Stack row, op:<item>:base its Base Mesh row.
  - `mode` (string): set (default: the only selected item), add (to the item selection, as the primary item), remove (from it) or toggle; 0-3 name the same, in that order.
  - `mask` (string): Accepted, not used yet (the map's mask).
- **`select.itemInstances`** — Select all instances of the selected source items, sources in selection order and each one's instances in the order they were made. The sources themselves and other selected items are dropped. Works in any selection mode.
  - `item` (item reference): One source item; omit to use the selected items.
  - `mode` (string): set (default: replace the selection) or add (keep the selection and add the instances).
- **`select.itemSource`** — Select the source of the instance item. Works in any selection mode.
  - `item` (item reference, required): The instance.
  - `mode` (string): set (default: replace the selection) or add (keep the selection and add the source).
- **`select.itemSourceSelected`** — Replace each selected instance by its source (once, however many instances share it); selected items that are not instances stay, listed first. Needs an instance selected. Works in any selection mode.
  - `mode` (string): set (default) or add.
- **`item.instanceSource`** — Make the selected instances (or items:) instances of another mesh. The new source is item: or the last-picked item; an instance given as the source stands for its own source, so there are no chains. Selected items that aren't instances are left alone. Refused when the source isn't a mesh or nothing would change.
  - `item` (item reference): The new source mesh (default the last-picked item).
  - `items` (string): Instance ids, comma-separated (default the other selected items).
- **`item.propagate`** — Copy the source (item: or the last-picked item) to every other selected item: each copy takes that item's world position and rotation, keeps the source's scale, and goes under that item's parent right after it. mode instance makes Mesh Instances of a mesh source (other items are copied); mode copy copies the source with all its children. group true puts the copies under a new Group Locator.
  - `item` (item reference): The source (default the last-picked item).
  - `mode` (string): instance (default) or copy.
  - `group` (boolean): Put the copies under a new Group Locator named after the source (default false).
- **`item.propagateChildren`** — Copy the children of the host (item: or the last-picked item) under every other selected item, keeping their local transforms. Mesh children become Mesh Instances. Refused when the host has no children.
  - `item` (item reference): The item whose children are copied (default the last-picked item).
- **`item.replaceWithInstance`** — Replace the selected items with Mesh Instances of the mesh (item: or the last-picked item). Each instance takes the replaced item's name, place in the Items list, parent, children and world position, rotation and scale. Group Locators, ancestors of the mesh and its own instances are left alone.
  - `item` (item reference): The mesh to instance (default the last-picked item).
- **`item.instanceToMesh`** — Make each selected instance (or items:) an independent mesh: it keeps its id, name, parent, place among its siblings, visibility, transform and polygon materials, and holds its own copy of the source's mesh. The source and its other instances are untouched. Items that aren't instances are ignored; refused when none is an instance. The converted items end up last in the selection.
  - `items` (string): Item ids, comma-separated (default the selected items).
- **`item.delete`** — Delete the active item; with `item`, that item whatever is selected (the rest of the selection stays); with only `children`, every selected item.
  - `children` (string): "delete" deletes their child items too; "root" moves them to the scene root in place (default).
  - `item` (item reference): The item to delete (an item id), or a mesh operation written op:<item>:<op> (Mesh Stack).
- **`item.name`** — Rename the active item or another one, a shader-tree layer, or a Mesh Stack or selection operation.
  - `name` (string, required): New name, 1–1024 bytes.
  - `layer` (integer): A shader-tree layer id to rename instead (Operandi's own argument).
  - `item` (item reference): An item id, a mesh operation op:<item>:<op> or a selection operation selop:<id>; default the active item.
- **`item.visibility`** — Show or hide an item, as its eye in the Items list does: visible true shows it, false hides it, left out toggles. A hidden item hides its children in the 3D view too unless children is false.
  - `item` (integer): Item id; default the active item.
  - `visible` (boolean): true shows the item, false hides it; left out, the eye toggles.
  - `children` (boolean): When hiding: true (default, as the eye with Auto Hide Child Items on) hides its children with it; false hides only the item.
- **`item.parent`** — Parent an item to another (or to the scene root).
  - `item` (item reference): Item id (default the active item), or a mesh operation op:<item>:<op> to move it in its Mesh Stack (with position).
  - `parent` (integer): New parent's id; omit for the scene root.
  - `keep_position` (boolean): true (default, as dragging in the Items list): the item stays where it is in the world, so its local transform changes. false: its local transform is kept, so it moves with its new parent.
  - `position` (integer): With item:op:<item>:<op>, the op's new place in evaluation order (0 runs first).
- **`meshop.create`** — Add a mesh operation to the selected mesh, directly above the selected row of its Mesh Operations list (on top when none is selected). Polygons selected on the Base Mesh become its Select by Index.
  - `type` (string, required): Op type, such as prim.cube.item, poly.bevel.item, pmodel.meshmerge (Merge Meshes), boolean.meshop.item, solidDrill.meshop.item or axisDrill.meshop.item; command_help meshop.create lists every type (types).
  - `mode` (integer): Accepted, not used yet.
  - `category` (string): Accepted, not used yet.
  - `applyDefaultPreset` (boolean): Accepted, not used yet.
- **`meshop.falloffAdd`** — Add a new falloff item (Linear, Radial, Cylinder or Noise) placed where the mesh is and fitted to the operation's shape, and link it into the operation's Falloffs as a new row on top. The falloff shapes only the operations it is linked to.
  - `type` (string, required): linear, radial, cylinder or noise; weightmap adds a Weight Map Falloff (set its map with meshop.falloffSet map:); the name of a kit's falloff (falloff.kit.loom.box) adds that one while its kit is on; group adds a new, empty falloff group.
  - `op` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A falloff group's item id: work on that group's rows instead of the op's own.
- **`meshop.falloffGroup`** — Wrap falloff rows in a new falloff group where the lowest of them was, as the row menu's Group does. The rows keep their order and settings; the group row gets a new row's settings.
  - `falloffs` (array of integers, required): The falloff items whose rows to group.
  - `op` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A falloff group's item id: work on that group's rows instead of the op's own.
- **`meshop.falloffLink`** — Link an existing falloff item into a mesh operation's Falloffs as a new row on top. One falloff can feed several operations, but not the same one twice.
  - `falloff` (integer, required): The falloff item's id.
  - `op` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A falloff group's item id: work on that group's rows instead of the op's own.
- **`meshop.falloffLinkSet`** — Set one falloff row of a mesh operation: Enable, Invert and Blend belong to the row, not the falloff item, so a shared falloff can blend differently on each operation. Rows are evaluated bottom first; the bottom row that's on starts the weight, so its Blend changes nothing. Settings not given keep their value.
  - `falloff` (integer, required): The falloff item's id.
  - `op` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A falloff group's item id: work on that group's rows instead of the op's own.
  - `enable` (boolean): The row is used (true) or skipped.
  - `invert` (boolean): Use 1 minus the falloff's weight.
  - `blend` (string): override, add, subtract, multiply, min or max: how the row combines with the rows below it.
- **`meshop.falloffMove`** — Move a falloff row of a mesh operation to a new place among its rows. position counts from the bottom row (0), which is evaluated first.
  - `falloff` (integer, required): The falloff item's id.
  - `position` (integer, required): The row's new place, 0 = bottom.
  - `op` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A falloff group's item id: work on that group's rows instead of the op's own.
- **`meshop.falloffSet`** — Set a falloff item's layers: {"first": <falloff>, "added": [[<falloff>, <mix>], ...]}, as scene files save them. Only Linear, Radial, Cylinder and Noise layers (and Invert) are taken. For a Weight Map Falloff, give map and/or strength instead; for a falloff from a kit, give values.
  - `falloff` (integer, required): The falloff item's id.
  - `layers` (object): The layers, as JSON.
  - `map` (string): A Weight Map Falloff's weight map, by name; none reads no map (every point weighs 1).
  - `strength` (number): A Weight Map Falloff's Strength, percent (100 = full).
  - `values` (object): Values of a kit's falloff, by key; the others stay.
- **`meshop.falloffUnlink`** — Take a falloff item out of a mesh operation's Falloffs. The falloff item stays in the scene (delete it with item.delete).
  - `falloff` (integer, required): The falloff item's id.
  - `op` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A falloff group's item id: work on that group's rows instead of the op's own.
- **`meshop.falloffUngroup`** — Put a falloff group row's rows back where the group row was, as the row menu's Ungroup does. The group item stays.
  - `falloff` (integer, required): The falloff group's item id.
  - `op` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A falloff group's item id: the group row is in that group's rows instead of the op's own.
- **`deformer.enable`** — Turn a mesh operation on or off (its eye); off passes its input through.
  - `deformer` (string): The op, op:<item>:<op>; default the selected one.
  - `enable` (boolean): Default true.
- **`deformer.freeze`** — Freeze a mesh operation and every op below it into the Base Mesh; the ops above stay live. With duplicate, the frozen copy is a new mesh item.
  - `duplicate` (boolean): Freeze into a new mesh item; default false.
  - `deformer` (string): The op, op:<item>:<op>; default the selected one.
  - `mesh` (integer): Accepted, not used yet.
- **`deformer.rebind`** — Rebind a Wrap mesh operation, as its Rebind button does: stick each point of the step's input to its nearest spot on the Target as they are now, and save that binding with the step. Refuses when the op isn't a Wrap or has no Target.
  - `deformer` (string): The Wrap op, op:<item>:<op>; default the selected one.
- **`deformer.stash`** — Store the mesh coming into a Stash step now (its Stash and Update Stash buttons): the step then passes that stored copy on, so the steps below can change without the steps above recomputing. With clear, forget it and pass the live mesh. Refuses when the op isn't a Stash step or a step below it failed. One undo step.
  - `deformer` (string): The Stash step, op:<item>:<op>; default the selected one.
  - `clear` (boolean): Forget the stored mesh; default false.
- **`operandi.meshStack.end`** — End a mesh item's Mesh Stack at one of its steps, as wiring that step into the stack's mesh output does: the steps after it keep their order and settings but aren't evaluated. Ending it at the last step turns them all on again; step:base turns them all off. One undo step.
  - `item` (integer, required): The mesh item whose stack it is.
  - `step` (string, required): The step's id (op:<op>), or base.
- **`operandi.meshStack.place`** — Place nodes on a mesh item's Mesh Stack graph level (stack:<item>), saved with the stack: base, result, op:<id>, sel:<id>, falloff:<id> or item:<id>, each key@x/y as drawn. forget drops nodes' places (a selection or falloff node no step uses leaves the level). Layout only, never the result. One undo step.
  - `item` (integer, required): The mesh item whose stack it is.
  - `place` (string): Places, key@x/y,... (op:3@120/40).
  - `forget` (string): Keys whose places to forget, key,...
- **`operandi.meshStack.unplug`** — Take a step off its Mesh Stack's chain: it keeps its settings but isn't evaluated, so the mesh passes through, and it moves to the top of the op list, shown under Unplugged. unplugged:false puts it back where it stands now (move it with item.parent first). One undo step.
  - `deformer` (string): The step, op:<item>:<op>; default the selected one.
  - `unplugged` (boolean): Off the chain (default true) or back on it.
- **`operandi.effector.mode`** — Set an effector item's Deformation Mode: world reads the effector's move in the world; local reads it against each deformed mesh's setup placement, as if the mesh were still at rest; the three local rotation modes apply only the effector's turn. One undo step.
  - `mode` (string, required): world, local, localYZ, localXZ or localXY.
  - `item` (integer): The effector item (default the active item).
- **`operandi.effector.setRest`** — Make an effector item's rest pose its current local transform. The meshes it drives go back to their undeformed shape until the effector moves again. One undo step.
  - `item` (integer): The effector item (default the active item).
- **`operandi.cage.add`** — Add a Cage Deformer step on top of a mesh's Mesh Stack, reading another mesh item as its cage, and bind it at once: moving or deforming the cage then moves the mesh inside with it. Default: select the cage, then the mesh last. One undo step.
  - `item` (integer): The mesh to deform (default the last selected item).
  - `cage` (integer): The cage mesh item (default the first other selected item).
- **`operandi.cage.bind`** — Bind or rebind a Cage Deformer step, as its Bind button does: the cage's points as they are now (its own stack included) become its rest shape, so the mesh stays where it is until the cage moves again. One undo step.
  - `deformer` (string): The step, op:<item>:<op> (default: item's top cage step, else the selected step).
  - `item` (integer): A mesh whose top Cage Deformer step to bind.
- **`operandi.cage.query`** — Read the Cage Deformer steps as JSON: steps (item, name, op, deformer, enabled, cage, cageName, cagePoints, strength, bound, restPoints, points; problem when the step has one). item limits it to one item's steps.
  - `item` (integer): Only this item's steps.
- **`operandi.curveDeformer.clearCurve`** — Set the Curve Item of a Spline Deformer, Bezier Deformer or Curve Constraint step back to none: it follows the mesh's own curves again. One undo step.
  - `deformer` (string): The step, op:<item>:<op>; default the selected one.
- **`operandi.curveDeformer.query`** — Read the Spline Deformer, Bezier Deformer and Curve Constraint steps as JSON: steps (item, name, op, deformer, type, curveItem, index, source own/item/missing, and with a Curve Item its curveItemName and curves; problem when the step has one). item limits it to one item's steps.
  - `item` (integer): Only this item's steps.
- **`operandi.curveDeformer.setCurve`** — Make a Spline Deformer, Bezier Deformer or Curve Constraint step follow a curve of another mesh item (Curve Index counts that item's curves), live where the item sits and as its own stack shapes it. curve:0 goes back to the mesh's own curves. One undo step.
  - `deformer` (string): The step, op:<item>:<op>; default the selected one.
  - `curve` (integer): The curve item's id; 0 clears it.
- **`cable.simulate`** — Simulate a Cable Sim mesh operation, as its Simulate button does: pin the drawn cable's ends to parts of the scene, solve every sample from Start Frame to End Frame with collision, and save the bake with the step. Refuses when the op isn't a Cable Sim or no end can be pinned.
  - `deformer` (string): The Cable Sim op, op:<item>:<op>; default the selected one.
- **`cable.assignSlots`** — Write the slot order that sorts the wires round each sheath mouth by their exit angle (at the current time) into the Cable Geometry step's Slot Order, as its Assign Slots button does. Refuses when the op isn't a Cable Geometry or there is nothing to sort.
  - `deformer` (string): The Cable Geometry op, op:<item>:<op>; default the selected one.
- **`mesh.freeze`** — Freeze the selected mesh's whole Mesh Stack into a plain mesh. No arguments.
- **`mirror.clone.create`** — Add a Mirror mesh operation (a Clone Effector with a pmodel.mirror generator) to the selected mesh, as meshop.create does. No arguments.
- **`array.clone.create`** — Add an Array mesh operation (a Clone Effector with a pmodel.array generator) to the selected mesh, as meshop.create does. No arguments.
- **`deformer.selectBaseMesh`** — Edit Base Mesh on or off: direct tools then edit the mesh's Base Mesh, with the stack's result drawn as a ghost.
  - `item` (integer): Item id; default the active item.
  - `select` (boolean): Default true.
- **`meshblend.new`** — Make a MeshBlend Item: a new mesh whose Mesh Stack blends the selected meshes (all Primaries, unioned) as smooth surfaces. The new item is selected and the sources are hidden, so only the result draws (they still shape it). No arguments.
- **`meshblend.addSource`** — Add a mesh to a MeshBlend Item with a role. A Trim acts on the Primaries in of, or on every Primary when of is left out. The mesh is hidden; it still shapes the result.
  - `item` (integer): Item id; default the active item.
  - `source` (integer, required): The mesh item to add.
  - `role` (string): primary (default), subtract or intersect.
  - `of` (array): For a Trim: the Primary mesh ids it acts on.
- **`meshblend.role`** — Change a MeshBlend source's role (primary, subtract or intersect). A new Trim acts on every Primary until Trim or Untrim changes that.
  - `item` (integer): Item id; default the active item.
  - `source` (integer, required): The source mesh.
  - `role` (string, required): primary, subtract or intersect.
- **`meshblend.trim`** — Relate Trims to Primaries: each Trim in source then acts on each Primary in of.
  - `item` (integer): Item id; default the active item.
  - `source` (array, required): The Trim mesh id, or a list of them.
  - `of` (array, required): The Primary mesh id, or a list of them.
- **`meshblend.untrim`** — Remove relationships: each Trim in source stops acting on each Primary in of.
  - `item` (integer): Item id; default the active item.
  - `source` (array, required): The Trim mesh id, or a list of them.
  - `of` (array, required): The Primary mesh id, or a list of them.
- **`meshblend.clearRole`** — Take a source out of a MeshBlend Item; it is an ordinary mesh again and is shown, unless another MeshBlend still uses it.
  - `item` (integer): Item id; default the active item.
  - `source` (integer, required): The source mesh.
- **`meshblend.source`** — Set a MeshBlend source's settings: enabled (in the result or not), subdivision (0-3, how finely its smooth surface becomes polygons) and keepCage (use the cage's points).
  - `item` (integer): Item id; default the active item.
  - `source` (integer, required): The source mesh.
  - `enabled` (boolean): In the result or not.
  - `subdivision` (integer): 0 to 3; 0 uses the cage as it is.
  - `keepCage` (boolean): Use the cage's points instead of the smooth surface.
- **`meshblend.strip`** — Give one strip of a MeshBlend Item its own Width and Profile (Override Defaults), or a width that tapers from startWidth to endWidth, by the strip's stable id as the MeshBlend panel lists it. clear removes the override.
  - `item` (integer): Item id; default the active item.
  - `id` (string, required): The strip, like 3-7-0 (its two sources' ids and its place).
  - `override` (boolean): Override Defaults on or off; default on for a new override.
  - `width` (number): Its Strip Width, a distance.
  - `profile` (number): Its Strip Profile in percent, 0 to 200.
  - `taper` (boolean): Taper on or off: the width runs from startWidth at the strip's Start end to endWidth at the other. Turning it on fills both with the strip's current width unless given. A strip that closes on itself has no ends and ignores it.
  - `startWidth` (number): Its width at the Start end while tapered, a distance.
  - `endWidth` (number): Its width at the far end while tapered, a distance.
  - `clear` (boolean): Remove the override.
- **`meshblend.convert`** — Freeze a MeshBlend Item's result into an ordinary mesh: in place, or as a new mesh item with duplicate.
  - `item` (integer): Item id; default the active item.
  - `duplicate` (boolean): Make a new mesh item; default false.
- **`selop.indexcreate`** — Give the selected mesh operation a Select by Index of the polygons selected on its Base Mesh. No arguments.
- **`selop.selection`** — Edit a mesh operation's Select by Index from the polygons selected on its Base Mesh.
  - `mode` (string): set (default), clear, add or remove; or 0 to 3.
  - `item` (string): The op, op:<item>:<op>; default the selected one.
- **`selop.create`** — Add a selection operation (index.selop.item, selbyrange.selop.item, pattern.selop.item, previous.selop, operandi.selset.selop, or operandi.group.selop for a new, empty selection group) on top of a mesh operation's Selection input, or of a selection group's rows. command_help selop.create lists every type (types), and command_help with a type's id gives its values. A rule's angles are in degrees.
  - `type` (string): The selection operation's type; required unless existing is given.
  - `existing` (integer): Link this selection item, already in the scene, instead of making a new one.
  - `item` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A selection group's item id: work on that group's rows instead of the op's own.
- **`selop.edit`** — Change values of, or remove, a mesh operation's selection operation (0 = bottom).
  - `index` (integer, required): Which selection operation, from the bottom (0).
  - `values` (object): Values to set: enable, invert, blendmode (override, add, subtract, multiply), convertfrom, tightconvert, space (model or world on geometric rules), and the kind's own (index, start, end, step, pattern, source, name; command_help with the type's id lists them). A rule's angles are in degrees, its distances in metres.
  - `remove` (boolean): Remove it instead.
  - `position` (integer): Move it to this place instead, 0 = bottom.
  - `item` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A selection group's item id: work on that group's rows instead of the op's own.
  - `space` (string): Geometric measurement space: model or world.
- **`selop.group`** — Wrap selection rows in a new selection group where the lowest of them was, as the row menu's Group does. The rows keep their order and settings; the group row gets a new row's settings.
  - `rows` (array of integers, required): The rows, counted from the bottom (0).
  - `item` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A selection group's item id: work on that group's rows instead of the op's own.
- **`selop.ungroup`** — Put a selection group row's rows back where the group row was, as the row menu's Ungroup does. The group item stays.
  - `index` (integer, required): The group row, counted from the bottom (0).
  - `item` (string): The op, op:<item>:<op>; default the selected one.
  - `group` (integer): A selection group's item id: work on that group's rows instead of the op's own.
- **`item.drop`** — Run a Drop Action, as when dragging items onto another in the Items list.
  - `action` (string, required): Drop action key; see the `actions` list in command_help item.drop.
  - `destination` (integer): The item dropped onto; default the last selected item, with the items selected before it as the sources (the Setup toolset's Match buttons).
  - `sources` (array of integers): Items dropped; default the item selection in order (without destination, all but the last).
  - `ray_origin` ([x, y, z]): Place / Place and Align only: world-space ray start, metres.
  - `ray_direction` ([x, y, z]): Place / Place and Align only: world-space ray direction.
- **`item.transform`** — Set an item's transform (one undo step). Values are absolute; channels not given keep their value.
  - `item` (integer): Item id; default the active item.
  - `translation` ([x, y, z]): Position relative to the parent, metres, absolute.
  - `rotation` ([x, y, z]): Euler angles, radians, absolute (X then Y then Z, as scene_info reports).
  - `scale` ([x, y, z]): Scale factors, absolute (1 = unscaled).
  - `shear` ([x, y, z]): The lean as [XY, XZ, YZ], absolute (0 = none): XY is how far the item's Y axis leans toward X per unit of Y, XZ Z toward X, YZ Z toward Y.
- **`symmetry.set`** — Set modelling symmetry.
  - `axis` (string): "off" (default), "x", "y" or "z".
  - `offset` (number): Symmetry plane offset along the axis, metres; default 0.
  - `join_at_center` (boolean): Dragged points stop at the symmetry plane, and mirrored pairs that meet there join on release; left out, it stays as it was.
- **`select.symmetrical`** — Add the symmetrical counterparts of the selection. No arguments.
- **`operandi.cloud.set`** — Set Point Cloud: mesh item (default the active item) becomes a points-only cloud, as the Replica tools make: points place the copies' pivots (item space, metres), rotations (XYZ angles in radians, as item rotations) and scales (factors; one number is a uniform scale) go in the cloud's Replica Rotation and Replica Scale maps, one per point. Each point's instance id is its index, so rewriting a cloud with as many points keeps every copy's random values. Point a Replicator's Point Source at the item (operandi.replicator.set) to place copies there. One undo step; a list of the wrong length or a value that isn't finite is refused and nothing changes.
  - `item` (integer): Mesh item id; default the active item.
  - `points` (array, required): Points as [x, y, z] lists.
  - `rotations` (array): Per point [x, y, z] rotation in radians; default none.
  - `scales` (array): Per point [x, y, z] scale, or one number for a uniform scale; default 1.
- **`operandi.generator.set`** — Sets kind (surface, curve or stitch, matching the item), source mesh ID, spacing in metres, seed and align. A Stitch Generator's other settings are under stitch: surface and mesh item IDs, edges (an edge selection set's name), placement (stitch_size, stitch_count, spacing_distance or stitches_per_inch), count, offset, gap_scale, vary_placement, vary_rotation, vary_scale, double, pattern (straight, cross, v or baseball), turn and insets.
  - `item` (integer, required): The item ID.
  - `settings` (object, required): Settings in scene-file JSON format. Omitted fields take their defaults, unless merge is true. In a typed line, enclose the JSON object in another pair of braces.
  - `merge` (boolean): True: only the fields given change; the rest keep their current values (item_get reports them).
- **`operandi.generator.freeze`** — Makes a mesh with one point per point and its attributes as vertex maps; every Instancer and operator that read the item reads the mesh instead.
  - `item` (integer, required): The item ID.
- **`operandi.pointOp.move`** — Swaps the operator with its neighbour in the instancer's chain; up is towards the Instancer.
  - `item` (integer, required): The item ID.
  - `instancer` (integer, required): The Instancer whose stack it is.
  - `direction` (string, required): up or down.
- **`operandi.pointOp.remove`** — Every item that read the operator reads its input instead.
  - `item` (integer, required): The item ID.
- **`operandi.pointOp.set`** — Sets input item ID, enabled, strength in percent, seed and kind (transform or shade with their settings, a shade with its mode).
  - `item` (integer, required): The item ID.
  - `settings` (object, required): Settings in scene-file JSON format. Omitted fields take their defaults, unless merge is true. In a typed line, enclose the JSON object in another pair of braces.
  - `merge` (boolean): True: only the fields given change; the rest keep their current values (item_get reports them).
- **`operandi.pushApart.set`** — Sets input item ID, shape, mode, padding in metres, iterations and remove_leftovers.
  - `item` (integer, required): The item ID.
  - `settings` (object, required): Settings in scene-file JSON format. Omitted fields take their defaults, unless merge is true. In a typed line, enclose the JSON object in another pair of braces.
  - `merge` (boolean): True: only the fields given change; the rest keep their current values (item_get reports them).
- **`operandi.replicator.addOperator`** — Makes a Point Transform or Point Shade that reads the Instancer's Point Source and becomes its new Point Source.
  - `item` (integer, required): The item ID.
  - `type` (string, required): transform or shade.
- **`operandi.replicator.detach`** — Detaches the given instance IDs at Display Density and selects the new roots.
  - `item` (integer, required): The item ID.
  - `ids` (array of integers, required): Picked instance IDs, distinct from item IDs.
- **`operandi.replicator.pickCopies`** — Selects the Instancer and picks the given instance IDs; add:true toggles them in the current pick. Any other selection change drops the pick.
  - `item` (integer, required): The item ID.
  - `ids` (array of integers, required): Instance IDs to pick, distinct from item IDs.
  - `add` (boolean): True: toggle the IDs in the current pick instead of replacing it.
- **`operandi.replicator.set`** — Sets the Instancer's Properties in scene-file units, including point_source and prototype item IDs, density and display_density in percent, and overrides by instance ID.
  - `item` (integer, required): The item ID.
  - `settings` (object, required): Settings in scene-file JSON format. Omitted fields take their defaults, unless merge is true. In a typed line, enclose the JSON object in another pair of braces.
  - `merge` (boolean): True: only the fields given change; the rest keep their current values (item_get reports them).
- **`rename.rename`** — Gives every selected item a name; the second and later ones get (2), (3) and so on.
  - `name` (string, required): The new name.
  - `type` (string): What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.
  - `subType` (string): Accepted and not used.
  - `layers` (array of integers): Shader Tree layers to rename as well as the selected items (Operandi's own argument).
- **`rename.searchAndReplace`** — Replaces a piece of text everywhere it occurs in the selected items' names.
  - `search` (string, required): The text to look for, as typed; no patterns.
  - `replace` (string): What to put there; left out, the text is taken out.
  - `ignoreCase` (boolean): Capitals make no difference; default false.
  - `type` (string): What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.
  - `subType` (string): Accepted and not used.
  - `layers` (array of integers): Shader Tree layers to rename as well as the selected items (Operandi's own argument).
- **`rename.addNumericSuffix`** — Adds a number to the end of the selected items' names, counting up in the order they were selected.
  - `separator` (string): Goes before the number; default _.
  - `startIndex` (signed integer): The first number; default 0, and below 0 counts from 0.
  - `minimumLength` (integer): Shorter numbers get zeros in front, up to 64; default 1.
  - `type` (string): What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.
  - `subType` (string): Accepted and not used.
  - `layers` (array of integers): Shader Tree layers to rename as well as the selected items (Operandi's own argument).
- **`rename.addPrefixSuffix`** — Adds text to the start or the end of the selected items' names.
  - `string` (string, required): The text to add.
  - `separator` (string): Goes between the text and the name; default nothing.
  - `prefixOrSuffix` (string): prefix (the start) or suffix (the end, the default).
  - `type` (string): What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.
  - `subType` (string): Accepted and not used.
  - `layers` (array of integers): Shader Tree layers to rename as well as the selected items (Operandi's own argument).
- **`rename.stripCharacters`** — Takes characters off the start or the end of the selected items' names; one always stays.
  - `startOrEnd` (string): start or end (the default).
  - `count` (signed integer): How many; default 1, and below 1 works like 1.
  - `type` (string): What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.
  - `subType` (string): Accepted and not used.
  - `layers` (array of integers): Shader Tree layers to rename as well as the selected items (Operandi's own argument).
- **`rename.toLower`** — Turns the selected items' names into lower case.
  - `type` (string): What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.
  - `subType` (string): Accepted and not used.
  - `layers` (array of integers): Shader Tree layers to rename as well as the selected items (Operandi's own argument).
- **`rename.toUpper`** — Turns the selected items' names into upper case.
  - `type` (string): What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.
  - `subType` (string): Accepted and not used.
  - `layers` (array of integers): Shader Tree layers to rename as well as the selected items (Operandi's own argument).
- **`rename.removeWhitespace`** — Takes every space out of the selected items' names.
  - `type` (string): What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.
  - `subType` (string): Accepted and not used.
  - `layers` (array of integers): Shader Tree layers to rename as well as the selected items (Operandi's own argument).
- **`item.addDeformer`** — Add a deformer step on top of the Mesh Stack of every selected mesh, driven by one new effector item, which is selected afterwards. A selected weight map limits it; selected polygons don't. morphDeform uses the picked morph map and has no effector.
  - `type` (string, required): rotation, deform.bend, deform.vortex (Twist), deform.magnet or morphDeform.
  - `mesh` (boolean): Accepted and not used.
  - `category` (string): Accepted and not used.
- **`weightMap.addDeformer`** — Add a Transform Effector step on top of the Mesh Stack of every selected mesh, driven by one new effector item, which is selected afterwards. A selected weight map limits it; without one it moves the whole mesh. No arguments.
- **`deform.lattice.create`** — Add a Lattice step on top of the selected mesh's Mesh Stack, with its effector item and its control points, which are locators under it.
  - `divX` (integer): Parts along X, 1 to 15; default 2. There is one more control point than parts.
  - `divY` (integer): Parts along Y, 1 to 15; default 4.
  - `divZ` (integer): Parts along Z, 1 to 15; default 2.
  - `autoFit` (boolean): Default true: the lattice is exactly the mesh's box. False: the unit box at the mesh's origin.
  - `parent` (string): The item the lattice goes under, by id, or none; default the mesh.
  - `mesh` (string): Not supported: select the mesh instead.
- **`deform.crvConst.create`** — Add a Curve Constraint step on top of the selected mesh's Mesh Stack: every point within Threshold (1 m) moves toward the nearest place on the curve, less the farther it is.
  - `curve` (string, required): The mesh item that holds the curve, by id, or none for the selected mesh's own curves.
- **`deform.wrap.create`** — Add a Mesh Wrap step on top of the selected mesh's Mesh Stack: moving the points of the cage mesh bends the mesh inside it. The cage must be a closed mesh whose polygons all face the same way, and it is fitted as it is now.
  - `cage` (string, required): The cage mesh item, by id.
  - `level` (integer): 1 to 6. Accepted and not used: the result is always exact.
- **`deform.spline.create`** — Add a Spline Nodes step on top of the selected mesh's Mesh Stack, with a row of node items around the world's origin. Moving a node bends the mesh; in Setup mode it moves the node's setup place instead.
  - `useMesh` (boolean): True: a node on each point of the selected mesh's first curve; number, axis and length aren't used.
  - `restMesh` (boolean): Not supported yet.
  - `number` (integer): How many nodes, 2 to 100.
  - `axis` (string): x, y or z: the world axis they are laid out on.
  - `length` (number): From the first node to the last, in meters.
  - `mesh` (string): Not supported: select the mesh instead.
- **`deform.bezier.create`** — Add a Bezier Nodes step on top of the selected mesh's Mesh Stack: as deform.spline.create, but each node item also has an incoming and an outgoing tangent (user channels inTangent and outTangent) and a break channel. With break off the outgoing tangent mirrors the incoming one.
  - `useMesh` (boolean): True: a node on each point of the selected mesh's first curve; number, axis and length aren't used.
  - `restMesh` (boolean): Not supported yet.
  - `number` (integer): How many nodes, 2 to 100.
  - `axis` (string): x, y or z: the world axis they are laid out on.
  - `length` (number): From the first node to the last, in meters.
  - `mesh` (string): Not supported: select the mesh instead.
- **`poly.pcrAssign`** — Make the selected polygons a command region, out of any other region they were in. Give it an item, a command or both. The command can be anything Undo takes back, a tool or a view change.
  - `name` (string, required): The region's name.
  - `selItem` (string): The item a click selects, by id.
  - `cmd` (string): The command line a click runs.
  - `color` (string): Red, green and blue from 0 to 1; default 0.5 1 0.5.
- **`poly.pcrName`** — Rename the command region the selected polygons are in; its other polygons go along.
  - `name` (string, required): The region's name.
- **`poly.pcrItemToSelect`** — Set the item a click on the command region of the selected polygons selects.
  - `item` (string, required): The item's id, or none.
- **`poly.pcrCommand`** — Set the command line a click on the command region of the selected polygons runs; empty for none.
  - `cmd` (string, required): The command line: anything Undo takes back, a tool or a view change.
- **`poly.pcrColor`** — Set the color the command region of the selected polygons lights up in.
  - `color` (string, required): Red, green and blue from 0 to 1.
- **`poly.pcrAdd`** — Add the selected polygons to the command region some of them are in already. No arguments.
- **`poly.pcrClear`** — Take the selected polygons out of their command region. A region without polygons goes. No arguments.
- **`item.pcrClear`** — Take the named command region off all its polygons, on every selected mesh.
  - `name` (string, required): The region's name.
- **`poly.pcrSelect`** — Select by the command regions the selected polygons are in: set leaves only them, add grows, remove takes them out, toggle turns each of their polygons on or off.
  - `mode` (string): set (default), add, remove or toggle.
- **`item.pcrSelect`** — Select the polygons of the named command region on every selected mesh, in Polygon mode.
  - `name` (string, required): The region's name.
  - `mode` (string): set (default), add, remove or toggle.
- **`operandi.actionLayer.new`** — Add a layer to the active action, right above the active layer, and make it active, one undo step. An additive layer adds to what is below it; an override layer replaces it, for every channel of the actor until it has a mask.
  - `type` (string): additive or override (default additive).
  - `name` (string): Its name (default Additive or Override).
- **`operandi.actionLayer.activate`** — Pick the layer that edits go to and that the timeline shows, one undo step.
  - `layer` (integer, required): Layer id.
- **`operandi.actionLayer.rename`** — Rename a layer, one undo step; a name in use gets (2).
  - `layer` (integer): Layer id (default the active action's active layer).
  - `name` (string, required): New name.
- **`operandi.actionLayer.duplicate`** — Copy a layer to right above it, one undo step. The copy becomes active and the original is muted, so nothing moves.
  - `layer` (integer): Layer id (default the active action's active layer).
- **`operandi.actionLayer.delete`** — Delete a layer with its keys, one undo step. When it was the active one, the lowest layer left becomes active.
  - `layer` (integer): Layer id (default the active action's active layer).
- **`operandi.actionLayer.mute`** — Turn a layer's Mute on or off, one undo step. A muted layer plays nothing and takes no edits.
  - `layer` (integer): Layer id (default the active action's active layer).
  - `on` (boolean): On or off (default the other).
- **`operandi.actionLayer.lock`** — Turn a layer's Lock on or off, one undo step.
  - `layer` (integer): Layer id (default the active action's active layer).
  - `on` (boolean): On or off (default the other).
- **`operandi.actionLayer.solo`** — Turn a layer's Solo on or off, one undo step. One layer can be soloed at a time; a muted layer stays silent.
  - `layer` (integer): Layer id (default the active action's active layer).
  - `on` (boolean): On or off (default the other).
- **`operandi.actionLayer.enable`** — Turn all layers of an action on or off, one undo step. While they are off, edits go into the action itself.
  - `action` (integer): Action id (default the current actor's active action).
  - `on` (boolean): On or off (default the other).
- **`operandi.actionLayer.mask`** — Limit an override layer to the selected (or given) items or channels, one undo step; more can be added later. The rest shows what is below and takes no edits in the layer.
  - `layer` (integer): Layer id (default the active action's active layer).
  - `from` (string): items or channels (default items, or channels when channels: is given).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
  - `channels` (string): item:name,... (default the selected channels).
  - `edited` (string): For the first mask: keep edits outside it by masking them too, or clear them (default keep).
- **`operandi.actionLayer.clearMask`** — Remove an override layer's mask, one undo step.
  - `layer` (integer): Layer id (default the active action's active layer).
- **`operandi.actionLayer.clear`** — Remove everything a layer holds, or only what it holds for some items or channels, one undo step.
  - `layer` (integer): Layer id (default the active action's active layer).
  - `from` (string): all, items or channels (default all, or items or channels when one is given).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
  - `channels` (string): item:name,... (default the selected channels).
- **`operandi.actionLayer.selectEdited`** — Select the items, or the channels, a layer holds values for.
  - `layer` (integer): Layer id (default the active action's active layer).
  - `as` (string): items or channels (default items).
- **`operandi.actionLayer.selectMasked`** — Select the items, or the animated channels, in an override layer's mask.
  - `layer` (integer): Layer id (default the active action's active layer).
  - `as` (string): items or channels (default items).
- **`operandi.actionLayer.bake`** — Write what the active action and its layers play into the action for the selected (or given) items, a key on every frame of the scene range, and take those items out of the layers, one undo step. Channels that don't move stay without keys.
  - `items` (string): Item ids, 1,2,3 (default the selected items).
- **`operandi.actor.new`** — Make an actor from the selected items or channels, or an empty one, one undo step; it becomes the current actor and has no actions yet.
  - `name` (string): Its name (default Actor).
  - `from` (string): items or channels, or empty for none (default items, or channels when channels: is given).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
  - `channels` (string): item:name,... (default the selected channels).
- **`operandi.actor.current`** — Pick the actor the panel shows and edits go to, one undo step. What plays doesn't change.
  - `actor` (string, required): Actor id, or none.
- **`operandi.actor.rename`** — Rename an actor, one undo step; a name in use gets (2).
  - `actor` (integer): Actor id (default the current actor).
  - `name` (string, required): New name.
- **`operandi.actor.delete`** — Delete an actor with all its actions, one undo step. Its items stay and go back to their scene or setup values.
  - `actor` (integer): Actor id (default the current actor).
- **`operandi.actor.add`** — Add the selected (or given) items or channels to an actor, one undo step.
  - `actor` (integer): Actor id (default the current actor).
  - `from` (string): items or channels (default items, or channels when channels: is given).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
  - `channels` (string): item:name,... (default the selected channels).
- **`operandi.actor.remove`** — Take items or channels out of an actor, one undo step. Their values in every action of the actor are deleted; adding them back doesn't bring them back.
  - `actor` (integer): Actor id (default the current actor).
  - `from` (string): items or channels (default items, or channels when channels: is given).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
  - `channels` (string): item:name,... (default the selected channels).
- **`operandi.actor.key`** — Key every already animated channel of an actor's items at the key time, whatever is selected, one undo step. Channels with no keys stay unkeyed.
  - `actor` (integer): Actor id (default the current actor).
- **`operandi.actor.selectItems`** — Select every item of an actor.
  - `actor` (integer): Actor id (default the current actor).
- **`operandi.actor.selectChannels`** — Select every channel of an actor that has keys now. Not an undo step.
  - `actor` (integer): Actor id (default the current actor).
- **`operandi.actor.query`** — Answers with every actor, its items, channels and actions, the active action of each and the channels it holds, and its poses, as JSON. Changes nothing. No arguments.
- **`operandi.action.query`** — Answers with one action's channels, each with its keys (frame, value, slopes) and its values at frames, as the action plays them, without making it active. action:none answers the actor's animation outside every action. With action layers the values are what all of them play and the keys are the active layer's, as in operandi.anim.query; layer:none answers the action without its layers and layer:<id> what one layer holds. A row's from says where it comes from: action, layer, scene (outside every action), setup or none; value is what a channel with no keys holds. Without channels or item it lists what the action holds; a channel named in channels is always listed. Changes nothing.
  - `action` (string): Action id, or none (default the current actor's active action).
  - `actor` (integer): With action:none: the actor (default the current one).
  - `channels` (string): item:name,... of the actor (default every channel the action holds).
  - `layer` (string): Layer id, or none for the action without its layers (default what plays).
  - `item` (integer): Only the channels of this item.
  - `frames` (string): Frames to evaluate each channel at, 0,12,24.
- **`operandi.action.new`** — Make an action of the current actor and make it active, one undo step. With transfer:true the scene-level keys of the actor move into it; otherwise it starts empty and they show through.
  - `name` (string): Its name (default Action).
  - `transfer` (boolean): Move the scene-level keys into it (default false).
- **`operandi.action.activate`** — Switch the action an actor plays, one undo step. none shows the scene-level animation; edits then show in every action with no value of its own (AA-25).
  - `action` (string, required): Action id, or none.
  - `actor` (integer): With action:none: the actor (default the current one).
- **`operandi.action.rename`** — Rename an action, one undo step; a name in use gets (2).
  - `action` (integer): Action id (default the current actor's active action).
  - `name` (string, required): New name.
- **`operandi.action.duplicate`** — Copy an action with its interpolation, one undo step; a name in use gets (2).
  - `action` (integer): Action id (default the current actor's active action).
  - `name` (string): The copy's name (default the action's own).
  - `activate` (boolean): Make the copy active (default false).
- **`operandi.action.import`** — Make a new action from another actor's action, one undo step; it becomes the active one. Items are matched by their place in the two parent-child trees, which must have the same shape; names don't matter. Only the actor's own items get values.
  - `from` (integer, required): The other actor's action id.
  - `actor` (integer): Actor id to import into (default the current actor).
  - `name` (string): The new action's name (default the source's).
- **`operandi.action.clear`** — Remove every key and value of an action, one undo step.
  - `action` (integer): Action id (default the current actor's active action).
- **`operandi.action.delete`** — Delete an action, one undo step.
  - `action` (integer): Action id (default the current actor's active action).
- **`operandi.action.interpolation`** — Set how an action plays between its keys, one undo step. The keys keep their own slopes, so curve brings the original back.
  - `action` (integer): Action id (default the current actor's active action).
  - `type` (string, required): curve, linear or stepped.
- **`operandi.action.offset`** — Move all keys of an action by a number of frames, one undo step.
  - `action` (integer): Action id (default the current actor's active action).
  - `frames` (number, required): Frames to move by; negative is earlier.
- **`operandi.action.move`** — Change the place of an action in the list, one undo step. Where two driven actions overlap, the higher one plays.
  - `action` (integer): Action id (default the current actor's active action).
  - `by` (number, required): Places to move down; negative moves up.
- **`operandi.action.autoFit`** — Turn Auto Fit on or off, for every actor and scene (a preference, not saved in the scene). While on, making an action active sets the current time range to its first and last key.
  - `on` (boolean): On or off (default the other).
- **`operandi.actorPose.store`** — Store the values showing at the current time as a pose of the current actor, one undo step; it becomes the active pose and nothing moves. A pose that would be empty is refused.
  - `name` (string): Its name (default Pose).
  - `from` (string): actor for all of it, or items (default actor, or items when items: is given).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
  - `channels` (string): edited (not at the setup value), animated (with keys) or all (default edited).
  - `transformsOnly` (boolean): Only position, rotation and scale (default false).
- **`operandi.actorPose.activate`** — Pick the pose Set applies, one undo step. Nothing moves.
  - `pose` (string, required): Pose id, or none.
  - `actor` (integer): With pose:none: the actor (default the current one).
- **`operandi.actorPose.set`** — Put a key at the key time on every channel the pose holds, in the actor's active action or at scene level, one undo step. Other channels are left alone.
  - `pose` (integer): Pose id (default the current actor's active pose).
- **`operandi.actorPose.update`** — Read the values of the channels the pose already holds again, one undo step.
  - `pose` (integer): Pose id (default the current actor's active pose).
- **`operandi.actorPose.add`** — Add the values the selected (or given) items of the actor show now to a pose, one undo step.
  - `pose` (integer): Pose id (default the current actor's active pose).
  - `from` (string): items, or actor for all of it (default items).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
  - `channels` (string): edited (not at the setup value), animated (with keys) or all (default edited).
  - `transformsOnly` (boolean): Only position, rotation and scale (default false).
- **`operandi.actorPose.remove`** — Take the selected (or given) items' values out of a pose, one undo step.
  - `pose` (integer): Pose id (default the current actor's active pose).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
- **`operandi.actorPose.rename`** — Rename a pose, one undo step; a name in use gets (2).
  - `pose` (integer): Pose id (default the current actor's active pose).
  - `name` (string, required): New name.
- **`operandi.actorPose.duplicate`** — Copy a pose, one undo step; a name in use gets (2).
  - `pose` (integer): Pose id (default the current actor's active pose).
  - `name` (string): The copy's name (default the pose's own).
- **`operandi.actorPose.delete`** — Delete a pose, one undo step.
  - `pose` (integer): Pose id (default the current actor's active pose).
- **`operandi.anim.query`** — Read animation state as JSON: current frame, fps, scene and current range, time display, Auto Key, snap, real time, end behavior, key time, playing, pending edits, markers, and each animated channel's keys (frame, value, slopes), value now and values at frames.
  - `channels` (string): Only these channels, item:name,...
  - `item` (integer): Only this item's channels.
  - `frames` (string): Frames to read each curve at, comma separated.
- **`operandi.channel.state`** — Read channel states as JSON: for each channel its item:name (layer:id:name for a shader layer), value now, whether it can hold keys, and its state: static, animated (keys, none at the key time), key, edited (not keyed yet), driven (a link, constraint or node wire sets it) or driver (it feeds a link).
  - `channels` (string): These channels, item:name or layer:id:name, comma separated.
  - `item` (integer): Every keyable channel of this item (default the selected item).
  - `layer` (integer): Every keyable channel of this shader-tree or environment layer.
- **`operandi.rig.query`** — Read rig pieces as JSON: id, kind, label, item, targets, refs, channels (name: value), missing, broken, inputs, outputs; with item, also its evaluated world (position, rotation XYZ radians, scale, axes), driven channels, whether it drives a piece, and its pivot.
  - `item` (integer): Only this item's pieces, plus its evaluated world.
- **`operandi.rig.compensation`** — Turn Compensation on or off (on: toggle, true or false). Rig commands default to it.
  - `on` (string): toggle (default), true or false.
- **`operandi.rig.constrain`** — Apply a constraint, one undo step. kind: position, rotation, scale, transform, direction, distance, path, pathPosition or pathNormal. items and targets as id lists (default the selection: first picked = item, the rest = targets; multiple:true = every item but the last gets its own constraint on the last). compensate keeps the item where it is (default Compensation).
  - `kind` (string, required): Constraint kind.
  - `items` (string): Constrained item ids, comma separated.
  - `targets` (string): Target item ids (curve items for paths), comma separated.
  - `multiple` (boolean): Each item gets its own constraint on the last selected.
  - `compensate` (boolean): Keep the item where it is (default Compensation).
- **`operandi.rig.unconstrain`** — Remove constraints of kind from items (default the selection), one undo step.
  - `kind` (string, required): Constraint kind.
  - `items` (string): Item ids, comma separated.
- **`operandi.rig.remove`** — Delete a rig piece (its keys go too), one undo step; a dynamic parent with compensate keeps the item where it is.
  - `piece` (integer, required): Rig piece id.
  - `compensate` (boolean): Keep the item where it is (default Compensation).
- **`operandi.rig.rename`** — Give a rig piece (constraint, link, modifier, IK solver) its own name in the Items list and Schematic, one undo step; an empty name goes back to the kind's label.
  - `piece` (integer, required): The rig piece.
  - `name` (string): The new name (empty: the kind's label).
- **`operandi.rig.set`** — Set a channel of a rig piece, one undo step; Auto Key keys it as for any channel. Names as operandi.rig.query lists them (influence 0-1, weight.0, axis 0/1/2, roll radians, percent 0-1...).
  - `piece` (integer, required): Rig piece id.
  - `channel` (string, required): Channel name.
  - `value` (number, required): New value.
- **`operandi.rig.upVector`** — Up vector of a direction constraint: item (its position defines up), with axis X/Y/Z (that item's axis is up); no item removes it (back to the Up Vector channels). One undo step.
  - `piece` (integer, required): Direction constraint id.
  - `item` (integer): Up item id; omit to remove.
  - `axis` (string): X, Y or Z: use that item's axis.
- **`operandi.rig.dynamicParentAdd`** — Add dynamic parents to item (default the selection: first picked = child, the rest = parents), one undo step. Index 0 is World. compensate keeps the child where it is.
  - `item` (integer): The child item id.
  - `parents` (string): Parent item ids, comma separated.
  - `compensate` (boolean): Keep the child where it is (default Compensation).
- **`operandi.rig.dynamicParentSet`** — Set the dynamic parent index, one undo step. compensate rewrites the offsets so nothing jumps; key (default: when Parent is animated and Auto Key is on) keys the switch and its offsets, stepped.
  - `item` (integer): The child item id.
  - `piece` (integer): Or the dynamic parent piece id.
  - `parent` (integer, required): 0 = World, 1.. = the parents in order.
  - `compensate` (boolean): Keep the child where it is (default Compensation).
  - `key` (boolean): Key the switch and offsets now.
- **`operandi.rig.dynamicParentRemove`** — Delete the item's dynamic parent, one undo step; compensate rewrites the item's own transform so it stays where it is now.
  - `item` (integer): The child item id (default the selection).
  - `compensate` (boolean): Keep the item where it is (default Compensation).
- **`operandi.rig.parent`** — Parent items to parent (default the selection: the last picked is the parent), one undo step; compensate keeps them where they are.
  - `items` (string): Child item ids, comma separated.
  - `parent` (integer): Parent item id.
  - `compensate` (boolean): Keep them where they are (default Compensation).
- **`operandi.rig.unparent`** — Unparent items (default the selection), one undo step; compensate keeps them where they are.
  - `items` (string): Item ids, comma separated.
  - `compensate` (boolean): Keep them where they are (default Compensation).
- **`operandi.rig.insert`** — Insert item above child in the hierarchy, one undo step; compensate keeps them where they are.
  - `item` (integer): The new parent.
  - `child` (integer): The item that goes under it.
  - `compensate` (boolean): Keep them where they are (default Compensation).
- **`operandi.rig.extract`** — Extract item from the hierarchy, one undo step; compensate keeps everything where it is.
  - `item` (integer): Item id (default the selection).
  - `compensate` (boolean): Keep them where they are (default Compensation).
- **`operandi.rig.pivot`** — Set the pivot position and/or rotation (x,y,z; metres and radians, in the item's space), one undo step; the geometry doesn't move.
  - `item` (integer): Item id (default the active item).
  - `position` (string): Pivot position x,y,z.
  - `rotation` (string): Pivot rotation x,y,z (radians).
- **`operandi.rig.linkAdd`** — Link driven (item:channel) to driver (item:channel), one undo step. mode direct (default: the raw value, no unit conversion) or relationship (through a curve keyed with operandi.rig.relationshipKey). Groups (pos, a vector user channel) link component by component; text channels are refused.
  - `driven` (string, required): The driven channel, item:name.
  - `driver` (string, required): The driver channel, item:name, or a modifier's output, <modifier id>:out.
  - `mode` (string): direct (default) or relationship.
- **`operandi.rig.linkRemove`** — Remove a link by piece, or every link driving driven (item:channel, or a group), one undo step.
  - `piece` (integer): The link piece id.
  - `driven` (string): The driven channel, item:name.
- **`operandi.rig.relationshipKey`** — Store a key on a relationship link's curve: driver and driven values (default the driver's current value and the driven channel's own value), smooth-flat, holding outside the keys. One undo step.
  - `piece` (integer, required): The relationship link id.
  - `driver` (number): Driver value.
  - `driven` (number): Driven value.
- **`operandi.rig.relationshipKeyRemove`** — Delete the relationship key at driver (default the driver's current value), one undo step.
  - `piece` (integer, required): The relationship link id.
  - `driver` (number): Driver value of the key.
- **`operandi.rig.userChannelAdd`** — Add a user channel to item (default the active item), one undo step. type float, distance, angle, percentage, time, integer, boolean, choice, string or divider; mode scalar, xy, xyz, rgb, rgba, uv or uvw (name.X... channels); default (the starting value; there is no value: argument), min, max; choices for a choice.
  - `item` (integer): Item id (default the active item).
  - `name` (string, required): Channel name (no spaces).
  - `display` (string): Display name.
  - `type` (string): Value type (default float).
  - `mode` (string): Components (default scalar).
  - `default` (number): Default value.
  - `min` (number): Minimum.
  - `max` (number): Maximum.
  - `choices` (string): Choice names, comma separated.
- **`operandi.rig.userChannelEdit`** — Edit a user channel, one undo step; renaming keeps its keys and links.
  - `item` (integer): Item id (default the active item).
  - `name` (string, required): Channel name.
  - `rename` (string): New name.
  - `display` (string): Display name.
  - `min` (number): Minimum.
  - `max` (number): Maximum.
  - `default` (number): Default value.
  - `type` (string): New value type for a number channel (CHL-76); it keeps its name and place.
  - `removeMin` (boolean): Remove the minimum (CHL-75).
  - `removeMax` (boolean): Remove the maximum (CHL-75).
- **`operandi.rig.userChannelRemove`** — Delete a user channel, its keys and every link using it, one undo step (the status line says how many links went).
  - `item` (integer): Item id (default the active item).
  - `name` (string, required): Channel name.
- **`operandi.rig.userChannelSet`** — Set a user channel's value (name.X for one component of a vector channel), one undo step; Auto Key keys it like any channel edit.
  - `item` (integer): Item id (default the active item).
  - `name` (string, required): Channel name.
  - `value` (number): The value: percents 0–1, angles radians, true/false for a boolean.
  - `text` (string): A String channel's text (instead of value).
- **`operandi.channelSet.create`** — Create a channel set from the named or selected channels, one undo step; it becomes the current set and its panel shows over the 3D view.
  - `name` (string): Its name (default Channel Set).
  - `channels` (string): item:name,... (default the channel selection, UIC-119).
- **`operandi.channel.lock`** — Lock or unlock channels, one undo step. A locked channel refuses value edits (item.channel, transform.channel, userChannelSet); reading and keying stay allowed.
  - `channels` (string): item:name,... (default the channel selection, UIC-119).
  - `lock` (boolean): true locks, false unlocks; left out it toggles (locks unless every channel is locked).
- **`operandi.channel.haulAssign`** — Assign a mouse button and direction to channels for Channel Haul, one undo step (Assign Hauling); none when nothing changes. A channel with no assignment hauls with the left button sideways.
  - `channels` (string): item:name,... (default the channel selection, UIC-119).
  - `button` (string, required): left, middle or right.
  - `axis` (string, required): sideways or up.
- **`operandi.channel.haulClear`** — Clear the Channel Haul assignments of the named channels (channels:), or of every channel of the named items (items:), one undo step (Clear Hauling); none when nothing changes.
  - `channels` (string): item:name,...
  - `items` (string): Item ids, comma separated; clears every assignment on those items.
- **`operandi.channel.setValues`** — Set number channels to the given values, one per channel in order, as one undo step (Channel Haul); none when every value is already there. A locked, driven or locked-item channel refuses the whole command. time: is where Auto Key puts keys.
  - `channels` (string): item:name,... (default the channel selection, UIC-119).
  - `values` (string, required): Numbers, comma separated, one per channel.
  - `time` (number): Seconds: the key time keys land at (default the current key time).
- **`operandi.channel.selectItems`** — Select the items that drive (direction:input) or are driven by (direction:output) the channels, from the rig's pieces and channel links.
  - `direction` (string, required): input or output.
  - `channels` (string): item:name,... (default the channel selection, UIC-119).
- **`operandi.key.removeValue`** — Delete every key of the channels and leave each static at its first key's value, one undo step.
  - `channels` (string): item:name,... (default the channel selection, UIC-119).
- **`operandi.channelSet.add`** — Add channels to a channel set, one undo step; ones already in it stay where they are.
  - `set` (integer): Channel set id (default the current set).
  - `channels` (string): item:name,... (default the channel selection, UIC-119).
- **`operandi.channelSet.remove`** — Remove channels from a channel set (all:true empties it), one undo step.
  - `set` (integer): Channel set id (default the current set).
  - `channels` (string): item:name,... (default the channel selection, UIC-119).
  - `all` (boolean): Remove every channel.
- **`operandi.channelSet.move`** — Move one row of a channel set to to: (0 is the top) or by: rows, one undo step.
  - `set` (integer): Channel set id (default the current set).
  - `channel` (string, required): The row, item:name.
  - `to` (integer): New place, 0 = top.
  - `by` (integer): Rows to move, negative = up.
- **`operandi.channelSet.rename`** — Rename a channel set, one undo step.
  - `set` (integer): Channel set id (default the current set).
  - `name` (string, required): New name.
- **`operandi.channelSet.delete`** — Delete a channel set, one undo step; the channels themselves are untouched.
  - `set` (integer): Channel set id (default the current set).
- **`operandi.channelSet.current`** — Pick the channel set whose panel shows over the 3D view, or none; view state, not an undo step.
  - `set` (string): Channel set id, or none.
- **`operandi.rig.bindUserChannel`** — Add a user channel of the same kind to target (named after the channel unless name is given) and link the channel to it, one undo step; the channel becomes driven.
  - `channel` (string, required): The channel to drive, item:name.
  - `target` (integer, required): Item that gets the user channel.
  - `name` (string): User channel name.
- **`operandi.rig.modifierAdd`** — Add a modifier, one undo step. kind expression, blend, math, mathMulti, logic, clamp, switch, measureDistance or random; output item:channel it drives (optional: a modifier added without one only exists until wired); inputs as name=item:channel,... (A, B, Blend, Min, Max, Index, Seed, A.X to B.Z, or an expression's variable names; up to 16), where <modifier id>:out reads another modifier's output; expr the expression (RG-60 syntax); op for math: add, subtract, multiply, divide, min, max or power; for mathMulti the same without power, and average; for logic: equal, notEqual, greaterThan, greaterThanOrEqual, lessThan, lessThanOrEqual, and, or.
  - `kind` (string, required): Modifier kind.
  - `output` (string): The driven channel, item:name.
  - `inputs` (string): Inputs, name=item:channel, comma separated.
  - `expr` (string): Expression text.
  - `op` (string): Operation of a Math, Math Multi or Logic.
  - `item` (integer): Item it belongs to before its output is wired. Defaults to the selected item. Use 0 to add it without an item.
- **`operandi.rig.modifierSet`** — Edit a modifier, one undo step: output item:channel, inputs name=item:channel,... (name= unwires; <modifier id>:out reads another modifier), expr, op. Loops are refused.
  - `piece` (integer, required): The modifier id.
  - `output` (string): The driven channel, item:name.
  - `inputs` (string): Inputs, name=item:channel, comma separated.
  - `expr` (string): Expression text.
  - `op` (string): Operation of a Math, Math Multi or Logic.
- **`operandi.rig.bake`** — Bake items (default the selection) over the current range (or start..end frames): their evaluated transforms become keys on every frame and their rig pieces are disabled, not deleted. One undo step.
  - `items` (string): Item ids, comma separated.
  - `start` (number): First frame (default the current range's).
  - `end` (number): Last frame (default the current range's).
- **`operandi.rig.schematic`** — Read the rig as Schematic nodes and wires: nodes (key item:<id> or piece:<id>, label, kind, inputs, outputs, broken, column) and wires (from, from_port, to, to_port, piece). No arguments.
- **`operandi.rig.schematicArrange`** — Lay out a workspace's nodes left to right (or top to bottom with vertical:true) by data flow, ordered to cut wire crossings, one undo step. Pinned nodes (operandi.graph.pin) never move: the rest lines up with them and slides past them (NG-212e). With nodes, just those (even hand-placed ones); without, every node not moved by hand since the last Arrange, placed below the hand-placed ones.
  - `workspace` (integer, required): The workspace id (operandi.rig.workspaces).
  - `nodes` (string): Node keys to arrange, comma-separated (item:<id>, piece:<id>).
  - `vertical` (boolean): Lay the nodes out top to bottom, for a Schematic whose flow runs down (NG-212); groups go as blocks either way (NG-212c). Left out: the page's own flow.
  - `compact` (boolean): Space the nodes for their compact size, for a Schematic that draws them compact (NG-212a). Left out: the page's own display.
  - `safeZone` (number): The smallest gap between two nodes, in page units (NG-212f; default 24).
  - `sizes` (string): Nodes drawn bigger than their node, key@width/height comma-separated (item:3@420/260): an unfolded Mesh Stack's frame, arranged as one block (NG-212h); a closed group (group:2@120/28), as one node-sized block.
- **`operandi.rig.schematicDisplay`** — Set the page's node display, one undo step. When the new node sizes bring two nodes closer than the safe zone, or make them overlap, the whole page is arranged again in the same step; otherwise every node keeps its place.
  - `workspace` (integer, required): The workspace id (operandi.rig.workspaces).
  - `display` (string, required): compact or expanded.
  - `vertical` (boolean): The flow, for a page that has none saved yet (the rig's default flow).
  - `safeZone` (number): The smallest gap between two nodes, in page units (NG-212f; default 24).
  - `sizes` (string): Nodes drawn bigger than their node, key@width/height comma-separated (item:3@420/260): an unfolded Mesh Stack's frame, arranged as one block (NG-212h); a closed group (group:2@120/28), as one node-sized block.
- **`operandi.rig.schematicFlow`** — Set the page's flow and arrange every node on it along the new flow (open groups inside first, then the page), one undo step: undo gives back the old flow and every node's old place. Picking the flow the page has does nothing.
  - `workspace` (integer, required): The workspace id (operandi.rig.workspaces).
  - `flow` (string, required): horizontal or vertical.
  - `compact` (boolean): The display, for a page that has none saved yet: arrange for compact nodes.
  - `safeZone` (number): The smallest gap between two nodes, in page units (NG-212f; default 24).
  - `sizes` (string): Nodes drawn bigger than their node, key@width/height comma-separated (item:3@420/260): an unfolded Mesh Stack's frame, arranged as one block (NG-212h); a closed group (group:2@120/28), as one node-sized block.
- **`operandi.rig.schematicChannels`** — Map channels on their items' nodes, one undo step: each channel's item comes onto the page (at at:, else arranged below) and the channel is mapped as an output (as:input for an input), the same on every page. Channels already shown there are left as they are.
  - `workspace` (integer, required): The workspace id.
  - `channels` (string, required): item:name pairs, comma-separated: 3:pos.X,3:rot.Y.
  - `at` (string): x/y on the page for items not on it yet.
  - `as` (string): output (the default) or input.
- **`operandi.graph.map`** — Map a channel on an item node, one undo step: as:input lets the graph drive it, as:output lets the graph read it, as:none removes the port and its wires. A channel can be both: its output then gives the value its input sets; side: takes off just one of the two. The mapping is the node's, the same on every Schematic page. Refused with the reason when it is already mapped on that side or would remove a locked wire.
  - `level` (string): The graph level: rig (the default) or stack:<mesh id>, a Mesh Stack graph.
  - `node` (string, required): The node: item:<id>, or on a stack level op:<step id> (a step's value).
  - `channel` (string, required): The channel: pos, pos.X, world, a user channel's name, or a step value's key (count, size.X).
  - `as` (string, required): input, output or none.
  - `side` (string): With as:none, the side to take off: input or output (default both).
- **`operandi.graph.group`** — Group the nodes, one undo step: nodes (and groups) that sit in the same group, or at the top, go into a new group there. The group's ports follow from the wires that cross its edge (NG-59), so the result never changes. Refused with fewer than two nodes or nodes from different groups. On a Node Material's graph the group is a MaterialX node graph, which can't hold another group or a surface.
  - `level` (string): On a Node Material's graph: mtlx:<graph id>. Left out: the rig.
  - `nodes` (string, required): Node or group keys, comma-separated: item:3,piece:7,group:12; free:Noise,free:Mix on a Node Material's graph.
  - `name` (string): The group's name (Group, Group 2... by default).
- **`operandi.graph.ungroup`** — Ungroup, one undo step: the group's nodes and groups go back where the group was. The wires never change (NG-57).
  - `level` (string): On a Node Material's graph: mtlx:<graph id>. Left out: the rig.
  - `group` (string, required): The group: group:<id> or its id; group:<name> on a Node Material's graph.
- **`operandi.graph.groupPortAdd`** — Add a kept group port, one undo step: an input (with the member inputs it feeds, and the outside output wired to it, if any) or an output (with the member output that feeds it and the outside inputs it feeds, if any). On the rig this is graph data only: its wires are added by their own commands. On a Node Material's graph the wires come with it.
  - `level` (string): On a Node Material's graph: mtlx:<graph id>. Left out: the rig.
  - `group` (string, required): The group: group:<id> or its id; group:<name> on a Node Material's graph.
  - `side` (string): input (the default) or output.
  - `name` (string): The port's name; none: the name of the node it's wired to inside the group, else outside, else none.
  - `type` (string): On a Node Material's graph: the port's type (float, color3...), when it isn't wired to anything yet.
  - `source` (string): The output it carries: node|channel (outside for an input, a member's for an output); <node>.<port> on a Node Material's graph.
  - `feeds` (string): An input's member inputs, node|channel or <node>.<port>, comma-separated.
  - `targets` (string): An output's outside inputs, node|channel or <node>.<port>, comma-separated.
- **`operandi.graph.groupPortRemove`** — Remove the kept port, one undo step. On the rig this is graph data only: the wires through it are removed by their own commands. On a Node Material's graph its wires go with it.
  - `level` (string): On a Node Material's graph: mtlx:<graph id>. Left out: the rig.
  - `group` (string, required): The group: group:<id> or its id; group:<name> on a Node Material's graph.
  - `port` (string, required): The port: #<id>, or its name on a Node Material's graph.
- **`operandi.graph.groupPortSet`** — Change the port, one undo step: a worked-out port (named by its source) becomes a kept one the first time. Graph data only.
  - `level` (string): On a Node Material's graph: mtlx:<graph id>. Left out: the rig.
  - `group` (string, required): The group: group:<id> or its id; group:<name> on a Node Material's graph.
  - `port` (string, required): The port: #<id>, or a worked-out port's source node|channel; its name on a Node Material's graph, where only name and index can change.
  - `name` (string): A new name; empty goes back to the name of what it's wired to.
  - `source` (string): The output it carries, node|channel; empty clears it.
  - `feeds` (string): An input's member inputs, node|channel, comma-separated (replaces the list).
  - `targets` (string): An output's outside inputs, node|channel, comma-separated (replaces the list).
  - `index` (integer): Its new place among the ports on its side, from 0.
- **`operandi.graph.groupRename`** — Rename the group, one undo step. Refused when the name is empty.
  - `level` (string): On a Node Material's graph: mtlx:<graph id>. Left out: the rig.
  - `group` (string, required): The group: group:<id> or its id; group:<name> on a Node Material's graph.
  - `name` (string, required): The new name.
- **`operandi.graph.groupMove`** — Move the nodes, one undo step: they leave their groups and go into the given group (or the top with group:level). The wires never change (NG-57); the group ports follow them, and a group left empty is removed. Refused when a group would go inside itself.
  - `nodes` (string, required): Node or group keys, comma-separated: item:3,piece:7,group:12.
  - `group` (string): The group to move into: group:<id>, or level (the default) for the top.
- **`operandi.graph.groupOpen`** — Open or close the group on the workspace, one undo step. Page layout only: wires inside a closed group are hidden, never removed.
  - `group` (string, required): The group: group:<id> or its id.
  - `workspace` (integer, required): The workspace id.
  - `open` (string): true, false or toggle (the default).
- **`operandi.graph.groups`** — Read the groups: key, name, parent, members, the workspaces where each is closed, and the sources of its input and output ports (node|channel). No arguments.
- **`operandi.graph.pin`** — Pin or unpin the nodes, one undo step: a layout flag on the page, never a change to the rig. Toggle pins them all unless every one is pinned.
  - `workspace` (integer, required): The workspace id (operandi.rig.workspaces).
  - `nodes` (string, required): Node keys, comma-separated (item:<id>, piece:<id>).
  - `on` (string): true, false or toggle (the default).
- **`operandi.graph.split`** — Open or close composed ports of the nodes, one undo step: a layout choice kept with the page, never a change to a wire. Toggle opens them all unless every one is open.
  - `workspace` (integer, required): The workspace id (operandi.rig.workspaces).
  - `nodes` (string, required): Item node keys, comma-separated (item:<id>).
  - `port` (string): One composed port (pos, rot, scl or a colour); every one when left out.
  - `on` (string): true, false or toggle (the default).
- **`operandi.graph.unfold`** — Unfold or fold the mesh nodes' stacks, one undo step: a layout flag on the page, never a change to the stack. Toggle unfolds them all unless every one is unfolded.
  - `workspace` (integer, required): The workspace id (operandi.rig.workspaces).
  - `nodes` (string, required): Mesh node keys, comma-separated (item:<id>); each needs a Mesh Stack to unfold.
  - `on` (string): true, false or toggle (the default).
- **`operandi.graph.wireElbows`** — Set the wire's elbows on the workspace, or on a Mesh Stack's graph level (level:stack:<item>, its nodes base, result, op:<id>...), one undo step: layout only, never a change to the rig. No points clears them.
  - `workspace` (integer): The workspace id (operandi.rig.workspaces); not with level.
  - `level` (string): A Mesh Stack's graph level instead: stack:<item>.
  - `wire` (string, required): The wire, by its ends: from|port>to|port, such as item:3|pos.X>piece:7|A.
  - `points` (string): The elbows from the output end: x/y,x/y in page units; none clears them.
- **`operandi.graph.noteAdd`** — Place a note, one undo step: layout only, saved with the page, never a change to the rig. text is percent-escaped: %0A a line break, %22 a quote, %25 a percent sign.
  - `workspace` (integer, required): The workspace id (operandi.rig.workspaces).
  - `at` (string, required): Its top-left corner: x/y in page units.
  - `size` (string): w/h in page units (200/100 by default; at least 60/30).
  - `text` (string): Its text, percent-escaped.
- **`operandi.graph.noteRemove`** — Delete the note, one undo step.
  - `note` (integer, required): The note id.
- **`operandi.graph.noteSet`** — Change the note, one undo step; give at least one of text, at and size.
  - `note` (integer, required): The note id.
  - `text` (string): New text, percent-escaped (%0A a line break).
  - `at` (string): New top-left corner: x/y.
  - `size` (string): New size: w/h (at least 60/30).
- **`operandi.graph.showValues`** — Show or hide the values, one undo step: a layout flag on the page, never a change to the rig.
  - `workspace` (integer, required): The workspace id (operandi.rig.workspaces).
  - `on` (string): true, false or toggle (the default).
- **`operandi.graph.ngPortAdd`** — Make a nodegraph port, one undo step: it carries the value of node's output channel and is drawn at at on the workspace. The name defaults to the source's node and channel; scope is local (the default) or global. Refused when the output already feeds a port, the name is taken, or the output doesn't exist.
  - `workspace` (integer, required): The workspace id.
  - `node` (string, required): The source node: item:<id> or piece:<id>.
  - `channel` (string, required): The source output channel.
  - `name` (string): The port's name, unique on the level.
  - `scope` (string): local (the default) or global.
  - `at` (string, required): Where the instance goes on the page: x/y.
- **`operandi.graph.ngPortMove`** — Move the port's instance on the workspace to at, one undo step. Never changes a result.
  - `port` (integer, required): The port id.
  - `instance` (integer): Which instance (0, the receiving one, by default).
  - `at` (string, required): The new place: x/y.
- **`operandi.graph.ngPortPlace`** — Place a giving instance of the port at at on the workspace, one undo step; feeds lists the inputs it stands for (each also needs its ordinary wire from the port's source, NG-67). Refused for the source's own node or a missing input.
  - `port` (integer, required): The port id.
  - `workspace` (integer, required): The workspace id.
  - `at` (string, required): Where the instance goes on the page: x/y.
  - `feeds` (string): Inputs it feeds, node|channel, comma-separated: piece:7|A.
- **`operandi.graph.ngPortFeed`** — Add inputs the giving instance feeds, one undo step (each also needs its ordinary wire from the port's source). Refused on the receiving instance.
  - `port` (integer, required): The port id.
  - `instance` (integer, required): The giving instance.
  - `feeds` (string, required): Inputs, node|channel, comma-separated.
- **`operandi.graph.ngPortUnfeed`** — Stop the giving instance feeding these inputs, one undo step (the ordinary wires from the port's source are removed separately). Refused for an input it doesn't feed.
  - `port` (integer, required): The port id.
  - `instance` (integer, required): The giving instance.
  - `feeds` (string, required): Inputs, node|channel, comma-separated.
- **`operandi.graph.ngPortUnplace`** — Remove the giving instance, one undo step; its wires are removed separately. Refused on the receiving instance (delete the port instead).
  - `port` (integer, required): The port id.
  - `instance` (integer, required): The giving instance.
- **`operandi.graph.ngPortRemove`** — Delete the port and its instances, one undo step.
  - `port` (integer, required): The port id.
- **`operandi.graph.ngPortBind`** — Bind the unbound port to node's output channel, with its receiving instance at at on the workspace, one undo step. The inputs its giving instances feed need their ordinary wires from the new source (NG-67). Refused when the port still has a source, the output already feeds a port, or it would feed its own node.
  - `port` (integer, required): The port id.
  - `workspace` (integer, required): The workspace id.
  - `node` (string, required): The new source node: item:<id> or piece:<id>.
  - `channel` (string, required): The new source output channel.
  - `at` (string, required): Where the receiving instance goes on the page: x/y.
- **`operandi.graph.ngPortSet`** — Change the port's name or scope, one undo step. Refused when the name is empty or taken.
  - `port` (integer, required): The port id.
  - `name` (string): The new name, unique on the level.
  - `scope` (string): local or global.
- **`operandi.graph.ngPortUnbind`** — Unbind the port, one undo step: its source and receiving instance go, and its giving instances stay with the inputs they fed, ready for ngPortBind. The source's wires to those inputs are removed separately.
  - `port` (integer, required): The port id.
- **`operandi.graph.add`** — Add a node, one undo step: kind makes a new piece (its key is the scene's next id, piece:<id>); target:item:<id> puts that item's node on page. along/across place it on page (x and y). Runs operandi.rig.modifierAdd and operandi.rig.schematicPlace as sub-commands. On a Node Material's graph the answer names the new node's key.
  - `level` (string): The level: rig (the default), stack:<mesh item id> for a Mesh Stack, or mtlx:<graph id> for a Node Material's graph (mtlxgroup:<graph id>-n<k> inside one of its groups).
  - `kind` (string): A node kind (graph.kinds): math, expression, blend, clamp, switch; on a Mesh Stack level, an op type (poly.bevel.item); on a Node Material's graph, a node and its type (free:noise3d:color3).
  - `after` (string): On a Mesh Stack level: the node the new step goes right after (base or op:<id>); left out, the step stays unplugged at along/across, or goes on top of the stack without them.
  - `place` (string): On a Mesh Stack level: other nodes' new places in the same step, key@x/y,... (the room an insert makes).
  - `target` (string): The item a reference node shows: item:<id>.
  - `page` (string): The page to put it on: its name, rig/<name> or its id.
  - `along` (number): Its x on the page, or in the Node Material's graph.
  - `across` (number): Its y on the page, or in the Node Material's graph.
  - `name` (string): On a Node Material's graph: its name; left out, it is named after its kind. Not supported on rig nodes yet.
- **`operandi.graph.arrange`** — Arrange a page, or only nodes, one undo step (runs operandi.rig.schematicArrange). How the page is drawn comes as arguments: vertical, compact, safeZone.
  - `level` (string): The level: rig (the default), or stack:<mesh item id> for a Mesh Stack.
  - `page` (string, required): The page: its name, rig/<name> or its id.
  - `nodes` (string): Only these nodes: {item:3,piece:7}.
  - `vertical` (boolean): The flow runs top to bottom.
  - `compact` (boolean): Space the nodes for their compact size.
  - `safeZone` (number): The smallest gap between two nodes (default 24).
- **`operandi.graph.connect`** — Wire from to to, one undo step, with the canvas's rules and refusals (graph.canConnect says the same). A wire already in the input is replaced. Runs the rig command the wire stands for as a sub-command.
  - `level` (string): The level: rig (the default), stack:<mesh item id> for a Mesh Stack, or mtlx:<graph id> for a Node Material's graph (mtlxgroup:<graph id>-n<k> inside one of its groups).
  - `from` (string, required): The output port, <node>.<port>: item:3.pos.X, piece:7.out, or free:Noise.out.g (one part) on a Node Material's graph.
  - `to` (string, required): The input port, <node>.<port>: piece:7.a, item:12.rot.Y, or free:Mix.fg on a Node Material's graph.
- **`operandi.graph.delete`** — Delete nodes, one undo step: an item's node leaves page with its wires and the item stays (give page); a rig piece is deleted with its wires; a group goes with what it holds; a note is deleted.
  - `level` (string): The level: rig (the default), stack:<mesh item id> for a Mesh Stack, or mtlx:<graph id> for a Node Material's graph (mtlxgroup:<graph id>-n<k> inside one of its groups).
  - `nodes` (string, required): Node keys: {item:3,piece:7}, or {free:Noise,group:Wear} on a Node Material's graph.
  - `page` (string): The page the item nodes leave: its name, rig/<name> or its id.
- **`operandi.graph.disconnect`** — Remove the wire into to, one undo step (runs operandi.rig.unwire). A piece's own wires and kit drivers' wires are refused with the reason.
  - `level` (string): The level: rig (the default), stack:<mesh item id> for a Mesh Stack, or mtlx:<graph id> for a Node Material's graph (mtlxgroup:<graph id>-n<k> inside one of its groups).
  - `from` (string): The output port the wire comes from, <node>.<port>: needed when the input takes several wires (a Mesh Stack's Merge Meshes sources).
  - `to` (string, required): The input port, <node>.<port>; on a Node Material's graph also several, {free:Mix.fg,free:Mix.bg}, as one undo step.
- **`operandi.graph.pageAdd`** — Add an empty page, one undo step (runs operandi.rig.workspaceAdd).
  - `level` (string): The level: rig (the default), or stack:<mesh item id> for a Mesh Stack.
  - `name` (string): The name (default Workspace).
- **`operandi.graph.pageRemove`** — Remove a page, one undo step (runs operandi.rig.workspaceRemove).
  - `level` (string): The level: rig (the default), or stack:<mesh item id> for a Mesh Stack.
  - `page` (string, required): The page: its name, rig/<name> or its id.
- **`operandi.graph.pageRename`** — Rename a page, one undo step (runs operandi.rig.workspaceRename).
  - `level` (string): The level: rig (the default), or stack:<mesh item id> for a Mesh Stack.
  - `page` (string, required): The page: its name, rig/<name> or its id.
  - `name` (string, required): The new name.
- **`operandi.graph.place`** — Place nodes on page, one undo step (runs operandi.rig.schematicPlace): one along (x) and one across (y) per node, in order; nodes not on the page come onto it. On a Mesh Stack level the places are saved with the stack (operandi.meshStack.place) and no page is given; on a Node Material's graph they are saved in the graph, and moving a node doesn't restart a render.
  - `level` (string): The level: rig (the default), stack:<mesh item id> for a Mesh Stack, or mtlx:<graph id> for a Node Material's graph (mtlxgroup:<graph id>-n<k> inside one of its groups).
  - `page` (string): On the rig: the page, its name, rig/<name> or its id.
  - `nodes` (string, required): Node keys: {item:3,piece:7}, or {free:Noise} on a Node Material's graph.
  - `along` (string, required): One x per node: {320,480}.
  - `across` (string, required): One y per node: {80,80}.
- **`operandi.graph.removeFromPage`** — Take nodes off page, one undo step (runs operandi.rig.schematicRemove).
  - `level` (string): The level: rig (the default), or stack:<mesh item id> for a Mesh Stack.
  - `page` (string, required): The page: its name, rig/<name> or its id.
  - `nodes` (string, required): Node keys: {item:3,piece:7}.
- **`operandi.graph.set`** — Set the own value of port, one undo step (on the rig, runs operandi.channel.setValues, the same channel edit as Properties). A modifier's unwired A, B, Min and so on hold a value too (it runs operandi.rig.set). On a Node Material's graph every layer using the graph follows. An input with a wire is refused.
  - `level` (string): The level: rig (the default), stack:<mesh item id> for a Mesh Stack, or mtlx:<graph id> for a Node Material's graph (mtlxgroup:<graph id>-n<k> inside one of its groups).
  - `port` (string, required): The port, <node>.<port>: item:3.pos.X, or free:Noise.amplitude on a Node Material's graph.
  - `value` (any): The value: a number; on a Node Material's graph also {0.5,0.5,0.5}, true, false or text.
  - `reset` (boolean): On a Node Material's graph: put back the input's default instead of a value.
- **`operandi.graph.setting`** — Change a node setting, one undo step (runs operandi.rig.modifierSet): name operation on a Math, Math Multi or Logic node, expression on an Expression node.
  - `level` (string): The level: rig (the default), or stack:<mesh item id> for a Mesh Stack.
  - `node` (string, required): The node, piece:<id>.
  - `name` (string, required): operation or expression.
  - `value` (string, required): The operation (add, multiply...) or the formula.
- **`operandi.graph.canConnect`** — Check a wire without making it: ok, the line the wire would run and the wire it would replace, or the reason, in the Schematic's own words (NG-403).
  - `level` (string): The level: rig (the default), stack:<mesh item id> for a Mesh Stack, material:<group layer id> for a Material Group, or mtlx:<graph id> for a Node Material's graph.
  - `from` (string, required): The output port, <node>.<port>: item:3.pos.X, piece:7.out.
  - `to` (string, required): The input port, <node>.<port>: piece:7.a, item:12.rot.Y.
- **`operandi.graph.kinds`** — Read the kinds of node the Add menu makes on the level: kind, name, and the inputs and outputs a new one has, with their types.
  - `level` (string): The level: rig, stack:<mesh item id> (its op types, with label and folder), material:<group layer id> or mtlx:<graph id>.
- **`operandi.graph.levels`** — Read the levels on the node graph model (rig so far) with their pages, as rig/<page name>. No arguments.
- **`operandi.graph.query`** — Read the level: nodes (key, kind, name, target, state, inputs and outputs with type and channel, parent group, and with a page its layout), wires (from and to ports, locked), groups, nodegraph ports, and with a page its stubs. Without a page, every node of the level and no layout.
  - `level` (string): The level: rig (the default), stack:<mesh item id> for a Mesh Stack, material:<group layer id> for a Material Group, or mtlx:<graph id> for a Node Material's graph.
  - `page` (string): The page: a workspace id, its name, or rig/<name>.
  - `nodes` (string): Only these nodes and their wires: keys, comma-separated.
  - `live` (boolean): Also give each port's live value, what it carries at the current frame (NG-371a).
- **`operandi.graph.types`** — Read every port type: its name, whether it carries data, its components, and the types it connects to.
  - `level` (string): The level: rig (the only one so far).
- **`operandi.graph.ngPorts`** — Read the nodegraph ports: id, name, global, source node and channel, and instances (workspace, x, y, receiving). No arguments.
- **`operandi.rig.schematicPlace`** — Place nodes on a workspace, one undo step: place puts each key at x/y (moving it if it is there already, marked as moved by hand unless pinned:false); nodes adds keys not on the page yet, arranged together below what is there (SC-60). Never changes the items or pieces.
  - `workspace` (integer, required): The workspace id.
  - `place` (string): key@x/y pairs, comma-separated: item:3@10/20,piece:7@-40/5.
  - `nodes` (string): Node keys to add without a place, comma-separated.
  - `pinned` (boolean): Mark placed nodes as moved by hand (default true).
- **`operandi.rig.schematicRemove`** — Remove nodes from a workspace page, one undo step. The items and rig pieces are untouched.
  - `workspace` (integer, required): The workspace id.
  - `nodes` (string, required): Node keys, comma-separated (item:<id>, piece:<id>).
- **`operandi.rig.workspaceAdd`** — Add a Schematic workspace, one undo step. place puts nodes on it at once (key@x/y pairs, as schematicPlace). The new workspace is the last in operandi.rig.workspaces.
  - `name` (string): The name (default Workspace).
  - `place` (string): key@x/y pairs, comma-separated.
  - `flow` (string): The page's own flow, horizontal or vertical (NG-44: the app gives the rig's default flow).
  - `display` (string): How the page draws its nodes, compact or expanded (NG-75).
- **`operandi.rig.workspaceClear`** — Remove every node from a workspace, one undo step; nothing in the scene changes.
  - `workspace` (integer, required): The workspace id.
- **`operandi.rig.workspaceRemove`** — Delete a workspace page, one undo step; nothing in the scene changes.
  - `workspace` (integer, required): The workspace id.
- **`operandi.rig.workspaceRename`** — Rename a workspace, one undo step.
  - `workspace` (integer, required): The workspace id.
  - `name` (string, required): The new name.
- **`operandi.rig.workspaces`** — Read the saved Schematic workspaces: id, name and nodes (key, x, y, pinned). No arguments.
- **`operandi.rig.unwire`** — Delete the wire at piece's port (a link: the link; a modifier: that input, or out; a constraint or dynamic parent: that target, the piece with its last), one undo step.
  - `piece` (integer, required): The rig piece id.
  - `port` (string, required): The piece's port (A, driver, target 2, out...).
- **`operandi.anim.setup`** — Turn Setup mode on or off (on: toggle, true or false). A view state: not an undo step.
  - `on` (string): toggle (default), true or false.
- **`operandi.anim.itemToSetup`** — Copy the current (edit) values of the items' animated channels into their setup values, one undo step. channels limits it to names such as pos.Y.
  - `items` (string): Item ids (default the selection).
  - `channels` (string): Only these channels, comma separated.
- **`operandi.anim.restoreSetup`** — Throw away the edit values (the keys) of the items' animated channels and put back their setup values, one undo step. channels limits it to names such as pos.Y.
  - `items` (string): Item ids (default the selection).
  - `channels` (string): Only these channels, comma separated.
- **`operandi.ik.addGoal`** — Add a goal at the joint's world place and position + orientation tasks on it (mode position, rotation or both), one undo step.
  - `joint` (integer): The joint (default the selected item).
  - `mode` (string): position, rotation or both (default).
- **`operandi.ik.addTask`** — Add a position or orientation task with no goal (mode), holding the joint at its world position or orientation now; one undo step.
  - `joint` (integer): The joint (default the selected item).
  - `mode` (string, required): position or orientation.
- **`operandi.ik.addToChain`** — Add joints (default the selection) to the full-body IK chain above them, one undo step.
  - `joints` (string): Joint ids, comma separated.
  - `piece` (integer): The solver (default the one above the joints).
- **`operandi.ik.assign`** — Make one full-body IK solver on the root joint covering its joint hierarchy (or the branches to the end joints listed after it), one undo step. Needs Setup mode; joints with scale are refused.
  - `joints` (string): The root, then any end joints (default the selection).
- **`operandi.ik.assignGoal`** — Wire tasks on the joint to goal (mode position, rotation or both), one undo step.
  - `joint` (integer): The joint (default the selected item).
  - `goal` (integer, required): The goal item.
  - `mode` (string): position, rotation or both (default).
- **`operandi.ik.remove`** — Remove the selected joint's (or piece's) IK solver with its tasks, joint IK settings and keys, one undo step.
  - `piece` (integer): The solver (default the selected chain's).
- **`operandi.ik.removeFromChain`** — Remove joints' branches (default the selection) from their full-body IK chain, one undo step.
  - `joints` (string): Joint ids, comma separated.
  - `piece` (integer): The solver (default the one above the joints).
- **`operandi.ik.removeTask`** — Remove the joint's position or orientation task (kind) or both, one undo step.
  - `joint` (integer): The joint (default the selected item).
  - `kind` (string): position or orientation (default both).
- **`operandi.ik.taskSet`** — Change the joint's tasks (kind, default both), one undo step: enable, weight, precision, joints (how far up the chain; -1 all).
  - `joint` (integer): The joint (default the selected item).
  - `kind` (string): position or orientation (default both).
  - `enable` (boolean): On or off.
  - `weight` (number): Pull (default 1).
  - `precision` (number): Default 1.
  - `joints` (number): Joints up the chain it moves (-1 all).
- **`operandi.ik.applyChain`** — Make the chain from root to end (default the selection: root, then end) one FABRIK IK chain, one undo step. Needs Setup mode. Adds <root>_IKGoal under <root>_IKRoot.
  - `joints` (string): Root and end joint ids, comma separated.
- **`operandi.ik.disable`** — Turn every IK solver off or on (on: toggle, true or false), one undo step. Setup mode only.
  - `on` (string): toggle (default), true or false.
- **`operandi.ik.match`** — Move each solver's goal onto its end joint's world position, rotation or both (mode), one undo step.
  - `piece` (integer): One solver (default every solver of the selected joints and goals).
  - `mode` (string): position, rotation or both (default).
- **`operandi.ik.selectSolvers`** — Select the root joints of the IK solvers of the selected joints and goals.
  - `piece` (integer): One solver (default every solver of the selected joints and goals).
- **`operandi.ik.selectSwitch`** — Select the chain's joints, goal and pole of the selected solvers (the switch channels' items).
  - `piece` (integer): One solver (default every solver of the selected joints and goals).
- **`operandi.ik.setKeys`** — Key (or with delete, remove the keys at the current time of) Blend, the chain's joints' position and rotation, the goal's position and rotation and the pole's position, one undo step.
  - `piece` (integer): One solver (default every solver of the selected joints and goals).
  - `delete` (boolean): Delete the keys instead (Shift+click).
- **`operandi.ik.switch`** — Switch the selected chains (mode toggle by their Blend, fk or ik), one undo step. To FK: the solved pose into the joints, keyed, Blend keyed 0. To IK: the goal and pole onto the FK pose, keyed, Blend keyed 1.
  - `piece` (integer): One solver (default every solver of the selected joints and goals).
  - `mode` (string): toggle (default), fk or ik.
- **`operandi.ik.updateRest`** — Re-read the rest pose of the selected solvers (or all), one undo step: the two-bone bend side and the chain's goal twist reference.
  - `piece` (integer): One solver (default every solver of the selected joints and goals).
  - `all` (boolean): Every solver (default the selected).
- **`operandi.ik.applyTwoBone`** — Make three joints (root, middle, end; default the selection in pick order) a two-bone IK chain, one undo step. Needs Setup mode; the chain's bend there is the side it keeps. Adds <root>_IKGoal under <root>_IKRoot.
  - `joints` (string): Root, middle and end joint ids, comma separated.
- **`operandi.ik.jointQuery`** — Read a joint's IK settings as JSON: active, enableLimits, limitFk, limitsAxis, maxVelocity and per axis X/Y/Z translate, translateWeight, rotate, rotateWeight, useLimits, min, max (degrees).
  - `joint` (integer): The joint (default the selected item).
- **`operandi.ik.jointSet`** — Change a joint's IK settings, one undo step: active, enableLimits, limitFk, limitsAxis X/Y/Z, maxVelocity (degrees), and per axis (X, Y, Z suffix) useLimits, min, max (degrees), translate, translateWeight, rotate, rotateWeight.
  - `joint` (integer): The joint (default the selected item).
  - `active` (boolean): The joint takes part in IK (default true).
  - `enableLimits` (boolean): Use the axes' limits (default false).
  - `limitFk` (boolean): Limits clamp FK edits too (default false).
  - `limitsAxis` (string): The axis down the bone: X, Y or Z (default Z).
  - `maxVelocity` (number): Degrees a solver step may turn it.
  - `useLimitsX` (boolean): Limit X.
  - `minX` (number): Degrees.
  - `maxX` (number): Degrees.
  - `translateX` (boolean): Full-body IK may move it along X.
  - `translateWeightX` (number): Translation weight on X.
  - `rotateX` (boolean): Full-body IK may turn it about X (default true).
  - `rotateWeightX` (number): 0 locks, above 1 favours X.
  - `useLimitsY` (boolean): Limit Y.
  - `minY` (number): Degrees.
  - `maxY` (number): Degrees.
  - `translateY` (boolean): Full-body IK may move it along Y.
  - `translateWeightY` (number): Translation weight on Y.
  - `rotateY` (boolean): Full-body IK may turn it about Y (default true).
  - `rotateWeightY` (number): 0 locks, above 1 favours Y.
  - `useLimitsZ` (boolean): Limit Z.
  - `minZ` (number): Degrees.
  - `maxZ` (number): Degrees.
  - `translateZ` (boolean): Full-body IK may move it along Z.
  - `translateWeightZ` (number): Translation weight on Z.
  - `rotateZ` (boolean): Full-body IK may turn it about Z (default true).
  - `rotateWeightZ` (number): 0 locks, above 1 favours Z.
- **`operandi.ik.pole`** — mode create (default) adds a pole locator one bone out on the bend side; assign uses pole (any item); remove goes back to Orient. One undo step.
  - `piece` (integer): The solver (default the selected chain's).
  - `mode` (string): create (default), assign or remove.
  - `pole` (integer): The item, for assign.
- **`operandi.ik.query`** — Read IK solvers as JSON: piece, kind, root, goal, pole, blend, enable, joints (joint, name, position, rotation w,x,y,z), distance (end to goal) and met (within tolerance).
  - `piece` (integer): Only this solver.
  - `time` (number): Seconds (default the current time).
  - `tolerance` (number): Met within this distance (default 0.001).
- **`operandi.pose.drag`** — Pose a hierarchy, one undo step (Auto Key keys what moved). mode ik (default): joint to world position to, the chain up to the nearest pin (or the root) follows, pins hold; rigid: the whole hierarchy moves (by, or so joint reaches to); twist: the joint turns angle degrees about its bone; fk: only the joint turns, aiming its bone at to.
  - `joint` (integer): The joint (default the selected item).
  - `to` (string): World position x,y,z.
  - `by` (string): Offset x,y,z (rigid).
  - `mode` (string): ik (default), rigid, twist or fk.
  - `angle` (number): Degrees (twist).
  - `pins` (string): Pinned joints, comma separated.
  - `root` (integer): The hierarchy's root (default the joint's top item).
  - `rootWeight` (number): 0 (default) keeps the root still; above 0 it moves too.
  - `pinWeight` (number): Position Pins weight (default 1).
  - `pinPrecision` (number): Position Pins precision (default 1).
- **`operandi.skel.add`** — Add a joint at a world position, as a child of parent (or a new chain's root), one undo step. symmetry X/Y/Z also adds the mirrored joint under the mirrored parent, named with the side suffixes; the parent is re-aimed at its new first child unless preserveAlignment.
  - `position` (string, required): World position x,y,z.
  - `parent` (integer): Parent joint id (none: a new root).
  - `symmetry` (string): off (default), X, Y or Z.
  - `prefix` (string): Name prefix (SK-15).
  - `name` (string): Base name (default Joint); a number is added.
  - `suffixPlus` (string): Suffix on the + side of the mirror plane (default _L).
  - `suffixMinus` (string): Suffix on the - side (default _R).
  - `direction` (string): Axis down the bone: X, Y or Z (default Z, SK-16).
  - `axis` (string): Axis across the bone (roll): X, Y or Z (default X).
  - `preserveAlignment` (boolean): Keep orientations instead of re-aiming (default false).
- **`operandi.skel.align`** — Re-aim a joint (or the selected joints), and with chain its descendants, at their first children, one undo step. Children keep their world places.
  - `joint` (integer): The joint (default the selected joints).
  - `chain` (boolean): Also its descendants (default true).
  - `direction` (string): Axis down the bone: X, Y or Z (default Z, SK-16).
  - `axis` (string): Axis across the bone (roll): X, Y or Z (default X).
  - `preserveAlignment` (boolean): Keep orientations instead of re-aiming (default false).
- **`operandi.skel.delete`** — Delete a joint, one undo step; its children move to its parent keeping their world places.
  - `joint` (integer, required): The joint.
- **`operandi.skel.insert`** — Split the bone from joint to its first child with a new joint at its middle, one undo step.
  - `joint` (integer, required): The joint whose bone is split.
  - `prefix` (string): Name prefix (SK-15).
  - `name` (string): Base name (default Joint); a number is added.
  - `suffixPlus` (string): Suffix on the + side of the mirror plane (default _L).
  - `suffixMinus` (string): Suffix on the - side (default _R).
  - `direction` (string): Axis down the bone: X, Y or Z (default Z, SK-16).
  - `axis` (string): Axis across the bone (roll): X, Y or Z (default X).
  - `preserveAlignment` (boolean): Keep orientations instead of re-aiming (default false).
- **`operandi.skel.move`** — Move a joint to a world position, one undo step. compensate (default true) keeps its children in place; off, they move with it. The parent and the joint are re-aimed unless preserveAlignment.
  - `joint` (integer, required): The joint.
  - `position` (string, required): World position x,y,z.
  - `compensate` (boolean): Children stay put (default true).
  - `direction` (string): Axis down the bone: X, Y or Z (default Z, SK-16).
  - `axis` (string): Axis across the bone (roll): X, Y or Z (default X).
  - `preserveAlignment` (boolean): Keep orientations instead of re-aiming (default false).
- **`operandi.skel.query`** — Read joints as JSON: id, name, parent, firstChild, children, position, boneLength, axes X/Y/Z. root limits it to that joint's chain, depth first.
  - `root` (integer): Only this joint's chain.
- **`operandi.skin.bind`** — Bind the meshes (items, default the selected meshes) to the skeleton under root (default the last selected joint), one undo step. Needs Setup mode. A failed Heat bind changes nothing and selects the points to fix.
  - `items` (string): Mesh item ids, comma separated (default the selected meshes).
  - `root` (integer): The root joint (default the last selected joint).
  - `type` (string): rigid, distance, visible or heat (default heat).
  - `falloff` (string): low, medium (default) or high.
  - `segments` (boolean): Bind as Segments: weight along each joint's line to its children (default true).
  - `limitWeights` (boolean): Keep at most weightsPerVertex joints a point (default false).
  - `weightsPerVertex` (integer): 1 to 8 (default 4).
  - `minimumWeight` (number): Drop weights below this, 0 to 1 (default 0).
  - `dualQuaternion` (boolean): The skin blends by dual quaternions (default false).
- **`operandi.skin.addInfluence`** — Add items of any kind (items, default the selected items other than the mesh) to the skin of a bound mesh (item, default the last selected bound mesh), each with an empty weight map named after it. An item moves its points by its own move from where it is now, like a joint. Items already in the skin are left alone. One undo step. Needs Setup mode.
  - `item` (integer): The bound mesh (default the last selected bound mesh).
  - `items` (string): Item ids, comma separated (default the other selected items).
- **`operandi.skin.bakeWeights`** — Write the effective weights (after normalise, limit, threshold, sharpness, smooth influences) into the joints' weight maps and reset those options, one undo step.
  - `item` (integer): The bound mesh (default the selected one).
- **`operandi.skin.fillByDistance`** — Give influences of a bound mesh's skin their weights by distance: points within radius of the item get weight, full at the item and fading to nothing at radius; the other influences' weights there shrink to make room. Measured in the setup pose. Points outside lose the influence. One undo step.
  - `item` (integer): The bound mesh (default the last selected bound mesh).
  - `influences` (string): Influence item ids, comma separated (default the selected items that are in the skin).
  - `radius` (number): Radius in metres (default 0.1).
- **`operandi.skin.query`** — Read the skin as JSON: item, op, interpolation, limitSources, maxSources, threshold, sharpness, world, joints (joint, name, map, enable, influence, missing). With vertex: weights (map: effective weight), rest and position (deformed, at time seconds, default now).
  - `item` (integer): The bound mesh (default the selected one).
  - `vertex` (integer): A point index.
  - `time` (number): Seconds (default the current time).
- **`operandi.skin.rebind`** — Add joints (default the selected joints) not yet in the skin of the meshes (items, default the selected meshes), with empty weight maps, leaving the other weights alone; one undo step. Needs Setup mode.
  - `items` (string): Mesh item ids (default the selected meshes).
  - `joints` (string): Joint ids, comma separated (default the selected joints).
- **`operandi.skin.removeInfluence`** — Take influences (joints or other items) out of a bound mesh's skin. Their weight maps are deleted unless keepMaps is true, and at each point they held the other influences are scaled back up to 100%. One undo step. Needs Setup mode.
  - `item` (integer): The bound mesh (default the last selected bound mesh).
  - `influences` (string): Influence item ids, comma separated (default the selected items that are in the skin).
  - `keepMaps` (boolean): Keep their weight maps on the mesh (default false).
- **`operandi.skin.set`** — Change the skin of a bound mesh, one undo step: interpolation local/linear/dualQuaternion, limitSources, maxSources 1-8, threshold 0-1, sharpness, world; with joint, that influence's enable and influence linear/smooth.
  - `item` (integer): The bound mesh (default the selected one).
  - `interpolation` (string): local (default), linear or dualQuaternion.
  - `limitSources` (boolean): Keep only the strongest maxSources joints a point.
  - `maxSources` (integer): 1 to 8 (default 3).
  - `threshold` (number): Ignore weights below this (0-1).
  - `sharpness` (number): Positive binds harder to the strongest joint, negative spreads.
  - `world` (boolean): Joints act in world space (default true).
  - `joint` (integer): One influence's joint, for enable and influence.
  - `enable` (boolean): That influence on or off.
  - `influence` (string): That influence's weights: linear or smooth.
- **`operandi.skin.unbind`** — Remove the skin from the meshes (items, default the selected meshes), one undo step; keepMaps false deletes the joints' weight maps too. Needs Setup mode.
  - `items` (string): Mesh item ids (default the selected meshes).
  - `keepMaps` (boolean): Keep the weight maps (default true).
- **`operandi.keySet.new`** — Make a key set, empty or from the selected channels or items, one undo step. It becomes the current one and the channel selection is cleared.
  - `name` (string): Its name (default Key Set).
  - `from` (string): empty, channels or items (default empty, or what channels: or items: gives).
  - `channels` (string): item:name,... (default the selected channels).
  - `items` (string): Item ids, 1,2,3 (default the selected items).
- **`operandi.keySet.add`** — Add channels, or whole items, to a key set, one undo step. An error when it has them already, or when no set is current and none is named.
  - `set` (integer): Key set id (default the current one).
  - `channels` (string): item:name,... (default the selected channels).
  - `items` (string): Item ids, 1,2,3: whole items instead of channels.
- **`operandi.keySet.remove`** — Take channels, or whole items, out of a key set, one undo step.
  - `set` (integer): Key set id (default the current one).
  - `channels` (string): item:name,... (default the selected channels).
  - `items` (string): Item ids, 1,2,3: whole items instead of channels.
- **`operandi.keySet.rename`** — Rename a key set, one undo step.
  - `set` (integer): Key set id (default the current one).
  - `name` (string, required): New name.
- **`operandi.keySet.delete`** — Delete a key set, one undo step. No other set becomes current.
  - `set` (integer): Key set id (default the current one).
- **`operandi.keySet.current`** — Pick the key set the Key button keys, or none; not an undo step.
  - `set` (string, required): Key set id, or none.
- **`operandi.keySet.key`** — Key every channel of a key set at the key time, whatever is selected, one undo step. Whole items in the set are passed by.
  - `set` (integer): Key set id (default the current one).
- **`operandi.drivenAction.set`** — Give an action a channel named Driver that plays it, one undo step: 0 is its first key and 1 its last. Nothing changes until the driver has two keys. Refused on an action that is driven already.
  - `action` (integer): Action id (default the current actor's active action).
- **`operandi.drivenAction.remove`** — Delete every driver of an action with its keys, one undo step.
  - `action` (integer): Action id (default the current actor's active action).
- **`operandi.drivenAction.keyForward`** — Key a driver from 0 at the current time to 1 after the length of the action, one undo step. A driver without keys is used; else a new one is added, so the action plays again.
  - `action` (integer): Action id (default the current actor's active action).
- **`operandi.drivenAction.keyReverse`** — Like keyForward, from 1 to 0.
  - `action` (integer): Action id (default the current actor's active action).
- **`operandi.drivenAction.enable`** — Let the drivers of an action play it or not, one undo step.
  - `action` (integer): Action id (default the current actor's active action).
  - `on` (boolean): On or off (default the other).
- **`operandi.drivenAction.disableAll`** — With on:true no driven action of the actor plays, and its active action does, one undo step. Each action keeps its own enable switch.
  - `actor` (integer): Actor id (default the current one).
  - `on` (boolean): True turns them off (default the other).
- **`operandi.drivenAction.selectDrivers`** — Select the drivers, so that the timeline and the Graph Editor show them.
  - `action` (integer): Action id (default the current actor's active action).
- **`operandi.onionSkin.add`** — Add onion skinning to an actor at the starting values, one undo step. The copies show while one of its actions is active, and not while playing.
  - `actor` (integer): Actor id (default the current one).
- **`operandi.onionSkin.remove`** — Remove onion skinning and its settings from an actor, one undo step.
  - `actor` (integer): Actor id (default the current one).
- **`operandi.onionSkin.set`** — Change the settings given, together one undo step; the others stay.
  - `actor` (integer): Actor id (default the current one).
  - `on` (boolean): Show the copies.
  - `mode` (string): frames | keys | markers: Copies every frameStep frames, at the active action's keys, or at the actor's and action's markers.
  - `before` (integer): Copies at earlier times, 0 to 5.
  - `after` (integer): Copies at later times, 0 to 5.
  - `frameStep` (integer): Frames between copies in frames mode, at least 1.
  - `colorBefore` (string): Color of the earlier copies as r,g,b, each 0 to 1.
  - `colorAfter` (string): Color of the later copies as r,g,b, each 0 to 1.
  - `alpha` (number): How solid the nearest copies are, 0 to 1; never drawn under 0.1.
  - `alphaStep` (number): What each further copy loses of it, 0 to 1.
  - `greyStep` (number): How far each further copy goes towards grey, 0 to 1.
  - `meshes` (string): none | selected | all: Which of the actor's meshes get copies.
  - `locators` (string): none | selected | all: Which of its other items get copies.
  - `lazy` (boolean): Redraw the copies when an edit is finished, not during it.
- **`operandi.onionSkin.show`** — Change the app-wide onion skin choices (a preference, not saved in the scene and not undoable).
  - `actors` (string): off | active | all: None, the current actor's, or every actor's.
  - `everyView` (boolean): In every 3D view, not just the active one.
- **`operandi.onionSkin.addMarker`** — Add a marker at the current time to the actor or its active action, one undo step. It goes when they are deleted.
  - `actor` (integer): Actor id (default the current one).
  - `to` (string): actor | action: Whose marker it is (default actor).
- **`operandi.audio.load`** — Put a WAV on the timeline, in place of the one there, one undo step. The scene links to the file and doesn't contain it. Start Time, Scrub and Mute stay as they are. A file that isn't a WAV, or is damaged, is refused.
  - `filename` (string): The WAV file. Omit in the app to choose one.
- **`operandi.audio.query`** — Read the timeline's sound as JSON: file (null without one), missing, start in frames, startTime in seconds, scrub and mute. No arguments.
- **`operandi.audio.remove`** — Take the sound off the timeline, one undo step. The file on disk, Start Time, Scrub and Mute stay. No arguments.
- **`operandi.audio.settings`** — Set the timeline sound's settings, one undo step; what isn't given stays. A start outside the scene range moves to the nearest end of it.
  - `start` (number): The frame where the sound begins; may lie between frames (10.5).
  - `startTime` (number): The same in seconds. Give one or the other.
  - `scrub` (boolean): Dragging the time slider plays the sound (default true).
  - `mute` (boolean): Silences the sound (default false).
- **`operandi.physics.makeDynamic`** — Make the selected (or given) mesh and locator items dynamic rigid bodies, keeping the settings of items that already are bodies; adds a Dynamics Solver when the scene has none. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.makeKinematic`** — Make the selected (or given) mesh and locator items kinematic rigid bodies: moved by their animation, never by the solver, pushing dynamic bodies. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.makeCollider`** — Make the selected (or given) mesh and locator items static colliders that dynamic bodies hit. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.remove`** — Remove the physics body from the selected (or given) items; they are ordinary items again. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.set`** — Set one setting of the selected (or given) physics bodies. One undo step.
  - `attr` (string, required): type, shape, massMode, density, mass, friction, bounce, margin, velocity, spin, sleep, asleep (start asleep until hit), reshape (the Mesh Stack runs on its shape after every frame), group, filter, size or solver.
  - `value` (any, required): The new value: a word, a number, on/off, or [x, y, z] for velocity and spin. SI units (kg/m³, kg, m, m/s, rad/s); solver 0 is the scene's first solver.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.solver.add`** — Add a Dynamics Solver item and select it. One undo step. No arguments.
- **`operandi.physics.solver.set`** — Set one setting of a Dynamics Solver. One undo step.
  - `attr` (string, required): enable, start, end, substeps, iterations, gravity, seed, checkpoint, timeScale, method or compute.
  - `value` (any, required): The new value; start and end take a frame or auto (the scene's time range), gravity [x, y, z] in m/s², timeScale the simulated time per frame (1 real time, 0.1 ten times slower; 0.001 to 100), method rapier or avbd, compute cpu or gpu (particles on the graphics card).
  - `item` (integer): The solver; default the selected one, else the scene's first.
- **`operandi.physics.rule.add`** — Add a rule to a Dynamics Solver: once a frame, on every particle of a Particles item, point of a Material Body or point of a cloth where its condition holds, it sets a value or a velocity component. One undo step.
  - `target` (integer): The Particles item, Material Body (liquids too), cloth, dynamic body or constraint (not a bond) it changes, or the Dynamics Solver for all its dynamic bodies.
  - `when` (string): The condition, an expression; empty applies everywhere. Reads @name values, @x @y @z @vx @vy @vz @speed @age @id, frame, time, dt, pi, rand(), near(Item), around(@name, radius) (the largest @name among the other elements within radius m); compares with < <= > >= == !=, joins with && || !.
  - `set` (string): The value it sets (letters, digits and _), or vx, vy, vz for the velocity; default heat.
  - `to` (string): The new value, an expression like the condition (abs, min, max, clamp, sqrt, sin, cos, floor, smoothstep, if(condition, then, else)); default 1.
  - `everySubstep` (any): on runs the rule after every substep instead of once a frame (rules on particles only); default off.
  - `item` (integer): The Dynamics Solver; default the selected one, else the scene's first.
- **`operandi.physics.rule.set`** — Set one part of a Dynamics Solver's rule: enable, target, when, set, to or everySubstep. One undo step.
  - `index` (integer, required): The rule's number, from 1 (as the Solver tab and the query list them).
  - `attr` (string, required): enable, target, when, set, to or everySubstep.
  - `value` (any, required): The new value: on/off (enable, everySubstep), an item id or none (target), or the text (when, set, to).
  - `item` (integer): The Dynamics Solver; default the selected one, else the scene's first.
- **`operandi.physics.rule.remove`** — Delete a Dynamics Solver's rule; the ones after it move up. One undo step.
  - `index` (integer, required): The rule's number, from 1 (as the Solver tab and the query list them).
  - `item` (integer): The Dynamics Solver; default the selected one, else the scene's first.
- **`operandi.physics.constraint.add`** — Add a Dynamics Constraint (fixed, ball, hinge, slider, spring, bond or custom) joining body A to body B, or to the world when only one body is selected; it is placed between their centres with the world's axes (a hinge turns about its X axis) and selected. One undo step.
  - `type` (string): fixed (glue), ball, hinge, slider, spring, bond or custom (each of the six axes set on its own); default fixed.
  - `bodyA` (integer): The body that moves; default the first selected body.
  - `bodyB` (integer): The body it is held to; default the second selected body, else the world.
- **`operandi.physics.constraint.set`** — Set one setting of the selected (or given) Dynamics Constraints. One undo step.
  - `attr` (string, required): type, bodyA, bodyB, limits, lower, upper, motor, motorSpeed, motorStrength, springEnd, restLength, stiffness, damping, breakForce, breakTorque, collide, enabled, follow (a constraint item to follow, or none) or followRatio; for a custom constraint also <axis>.<field>, axis moveX, moveY, moveZ, turnX, turnY or turnZ and field mode (free, locked, limited), lower, upper, drive (none, motor, spring), velocity, maxForce, target, stiffness or damping.
  - `value` (any, required): The new value: a word, a number, on/off, an item id (bodyB 0 or world: the world) or [x, y, z] for springEnd. SI units (rad or m, rad/s or m/s, N·m or N, N/m); breakForce and breakTorque none or 0 never break, restLength auto keeps the start distance.
  - `item` (integer): The constraint; default the selected ones.
- **`operandi.physics.constraint.strength`** — Multiply the Break Force and Break Torque of the selected bonds (or of every bond under or joined to the selected pieces or shattered group) by factor, as much as the active falloff weighs each bond's position: weight 1 takes the whole factor, weight 0 keeps the bond as it is. With no falloff every bond gets the whole factor. Reads Linear, Radial, Cylinder and Noise falloffs. One undo step.
  - `item` (integer): The item; default the selected items.
  - `factor` (number, required): What the break limits are multiplied by at full weight: below 1 weaker, above 1 stronger (0.001 to 1000).
- **`operandi.physics.glue`** — Join every pair of the selected physics bodies whose bounding boxes touch (or are at most distance apart) with a fixed constraint; pairs glued already are skipped. One undo step.
  - `distance` (number): How far apart two bodies may be and still be glued, metres; default 0.001.
- **`operandi.physics.force.add`** — Add a Dynamics Force of the given type at the middle of the selection (or position), its axis along world Y; it pushes every dynamic body of every solver until its falloff or body list says otherwise. One undo step.
  - `type` (string): directional, wind, radial, newton, drag, vortex, turbulence, surface, flow (a Smoke Domain's air) or water (floats bodies on flat water at the force, or on the picked Ocean item's sea); default directional.
  - `position` (array): Where it goes, [x, y, z] in metres; default the middle of the selection, else the origin.
- **`operandi.physics.force.set`** — Set one setting of the selected (or given) Dynamics Forces. One undo step.
  - `attr` (string, required): type, strength, ignoreMass, speed, softening, spinDrag, inward, frequency, octaves, seed, falloff, falloffSize, curve, invert, bodies, enable, surface, domain, byValue, water, waterDensity, waterDrag, wake, wakeSize, wakeCell or wakeDamping.
  - `value` (any, required): The new value: a word, a number, on/off, [x, y, z] for falloffSize, a list of item ids it pushes (or all) for bodies: dynamic bodies, Particles, cloth, Material Bodies, liquids or Smoke Domains, a mesh item id (or none) for surface, a Smoke Domain item id (or none) for domain, a simulation value's name (or none) for byValue (the push on each particle, cloth point or grain is scaled by that value, 0 to 1), an item with an Ocean op (or none for flat water at the force) for water. SI units: strength in N (m/s² with ignoreMass; wind and flow 1/s; water × Archimedes' lift), speed m/s (water: the current along the force's Z axis), sizes m, waterDensity kg/m³, waterDrag 1/s; wake on/off makes the floating bodies' waves over a square wakeSize m wide around the force, wakeCell m cells, wakeDamping 1/s; softening is where a Surface force fades out near the surface.
  - `item` (integer): The force; default the selected ones.
- **`operandi.physics.particles.add`** — Add a Particles item (its points are the simulated particles) and a Particle Emitter of the given type at the middle of the selection (or position), shooting along world Y; a surface emitter emits from the selected mesh. Adds a Dynamics Solver when the scene has none. One undo step.
  - `type` (string): point, sphere, box, disc, surface (a mesh's polygons), impacts (where bodies hit), hits or deaths (of particles), breaks (where constraints break), elements (where elements have a value, by byValue); default point.
  - `position` (array): Where the emitter goes, [x, y, z] in metres; default the middle of the selection, else the origin.
  - `surface` (integer): A surface emitter's mesh item; default the selected mesh.
- **`operandi.physics.particles.set`** — Set one setting of the selected (or given) Particles items. One undo step.
  - `attr` (string, required): enable, solver, radius, mass, drag, dragBySize, gravityScale, collide, bounce, friction, roll, dieOnHit, keepApart, pushBodies, displaySize, colorBy, colorLow, colorHigh, colorFrom, colorTo, maxParticles, prototypes or seed.
  - `value` (any, required): The new value: a number, on/off, or an item id (solver; none for the first). SI units: radius m, mass kg, drag 1/s. colorBy a value's name (or none), colorLow and colorHigh [r, g, b] 0 to 1, colorFrom and colorTo numbers: the viewport shows the particles from colorLow at colorFrom to colorHigh at colorTo by that value (only the drawing).
  - `item` (integer): The Particles item; default the selected ones.
- **`operandi.physics.particles.replicate`** — Add a Replicator whose Point Source is the selected (or given) Particles item and whose prototypes are the other selected meshes; with several, each particle picks one (the item's Prototypes is set to their number). Copies turn and scale with their particles. One undo step.
  - `item` (integer): The Particles item; default the selected one.
- **`operandi.physics.replicas.freeze`** — Freeze Simulation on the selected (or given) Instancers that are physics bodies: each copy's point takes the place and turn the copy has at the current frame (its random offsets stay), and the Instancer stops being a body. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.emitter.add`** — Add a Particle Emitter of the given type at the middle of the selection (or position), shooting along world Y, feeding the selected (or given, else the first) Particles item. One undo step.
  - `type` (string): point, sphere, box, disc, surface (a mesh's polygons), impacts (where bodies hit), hits or deaths (of particles), breaks (where constraints break), elements (where elements have a value, by byValue); default point.
  - `position` (array): Where it goes, [x, y, z] in metres; default the middle of the selection, else the origin.
  - `surface` (integer): A surface emitter's mesh item; default the selected mesh.
  - `system` (integer): The Particles item it feeds; default the selected one, else the first.
- **`operandi.physics.emitter.set`** — Set one setting of the selected (or given) Particle Emitters. One undo step.
  - `attr` (string, required): enable, system, type, size, surface, eventSystem (also what an elements emitter emits from: Particles, cloth, Material Body, body or the solver), byValue, inheritValues, minImpulse, rate, burst, start, end, speed, speedRandom, spread, inherit, lifetime, lifetimeRandom, particleSize, sizeRandom, spin, randomRotation or value.
  - `value` (any, required): The new value: a word, a number, on/off, [x, y, z] for size, an item id (none to clear), a frame or auto for start and end, a value's name (none to clear) for byValue. Rate per second (per event for impacts, hits, deaths, breaks; per element and unit of the value for elements), speed m/s, spread degrees, lifetime s, spin rad/s; value a number or none (with name).
  - `name` (string): With attr:value: the simulation value's name, letters, digits and _ (stick, sleep, remove or one of your own); value none takes it away.
  - `item` (integer): The emitter; default the selected ones.
- **`operandi.physics.cloth.make`** — Make the selected (or given) meshes cloth: their polygons stretch, bend, fall and collide with the physics bodies, their lines (polylines, two-point polygons) hang as ropes, and points in their Pin map follow the item. preset:softBody starts them as soft bodies that keep their shape, preset:solidBody as solid bodies filled with tetrahedra. Adds a Dynamics Solver when the scene has none. One undo step.
  - `preset` (string): cloth (default), softBody: Keep Shape 0.5, stiffer bend and stretch, or solidBody: Solid on with VBD (Cage on from 1000 points; closed meshes only).
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.cloth.remove`** — Take the cloth settings off the selected (or given) meshes; their Pin maps stay. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.cloth.set`** — Set one setting of the selected (or given) cloth meshes. One undo step.
  - `attr` (string, required): enable, solver, mass, stretch, bend, strainLimit, tethers, pressure, drag, dragAlong, damping, gravityScale, collide, pushBodies, thickness, friction, selfCollide, substeps, shape, massPerLength, method, passes, solid, tetSize, density, stiffness, poisson, cage or value.
  - `value` (any, required): The new value: a number, on/off, or an item id (solver; none for the first). SI units: mass kg/m², stretch and bend m/N, thickness m; strainLimit and pressure 0 for off; shape (Keep Shape) 0 to 1, massPerLength kg/m for lines; method xpbd or vbd; solid on fills a closed mesh with tetrahedra about tetSize m apart, with density kg/m³, stiffness (Young's modulus) Pa and poisson 0 to 0.49 (cage on: a coarse cage carries the mesh); value a number or none (with name).
  - `name` (string): With attr:value: the simulation value's name, letters, digits and _ (stick, sleep, remove or one of your own); value none takes it away.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.cloth.pin`** — Pin (or with pinned:false unpin) the selected (or given) points of a mesh: weight 1 in its Pin weight map, which cloth reads. One undo step.
  - `item` (integer): The mesh; default the one whose points are selected.
  - `points` (array): Point indices; default the selected points.
  - `pinned` (boolean): false unpins them; default true.
- **`operandi.physics.cloth.attach`** — Attach (or with attached:false take off) the selected (or given) points of a cloth, rope or soft body to a rigid body item: weight 1 in a weight map the cloth names for that body. The points move with the body; a dynamic body is pulled by them in turn. Attached points stop being pinned, and a point hangs on one body only. One undo step.
  - `item` (integer): The cloth mesh; default the one whose points are selected.
  - `body` (integer, required): The rigid body item the points hang on.
  - `points` (array): Point indices; default the selected points. With attached:false and no points, all of them come off.
  - `map` (string): The weight map that holds them; default the body's map so far, or "Attach <body>".
  - `attached` (boolean): false takes them off; default true.
- **`operandi.physics.cloth.freeze`** — Freeze Simulation on the selected (or given) cloth meshes: their points take the simulated shape at the current frame and the meshes stop being cloth. With duplicate (Duplicate and Freeze), each cloth gets a new mesh item with that shape and no cloth, the cloths stay as they are, and the new items are selected. One undo step.
  - `item` (integer): The item; default the selected items.
  - `duplicate` (boolean): Duplicate and Freeze: new mesh items take the shape, the cloths stay; default false.
- **`operandi.physics.continuum.make`** — Make the selected (or given) closed meshes sand, snow, soil, slurry, liquid or jelly: at the solver's start frame their inside fills with material points (liquid: FLIP particles) that fall, pile, splash and collide with the physics bodies inside a box around the mesh. The simulated frames show the mesh as one point per grain, which a Replicator can instance. A mesh that already is one changes type. Adds a Dynamics Solver when the scene has none. One undo step.
  - `type` (string): sand (default), snow, soil, slurry (a thick liquid on the material-point solver), liquid (the FLIP solver) or jelly (an elastic solid: jelly, rubber, foam).
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.continuum.remove`** — Take the material settings off the selected (or given) meshes. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.continuum.set`** — Set one setting of the selected (or given) sand, snow, soil or liquid meshes. One undo step.
  - `attr` (string, required): enable, solver, type, preset, resolution, domainMargin, domain, grow, velocity, gravityScale, collide, pushBodies, friction, frictionAngle, cohesion, stiffness, density, poissonRatio, criticalCompression, criticalStretch, hardening, bulkModulus, viscosity, splash, noSlip, openTop, apic, reseed, surfaceTension, liquidViscosity, liquidDensity, interfaceTension, separation, keepFull, keepFullStart, keepFullEnd, narrowBand, cfl, maxSubsteps, method, iterations, value, fillMesh, takeFrom, takeBy, colorBy, colorLow, colorHigh, colorFrom or colorTo.
  - `value` (any, required): The new value: a number, on/off, a type word, [x, y, z] (velocity), auto or [minX, minY, minZ, maxX, maxY, maxZ] (domain), or an item id (solver; none for the first). SI units: resolution and domainMargin m, frictionAngle degrees, cohesion and stiffness Pa (0 the material's own), density kg/m³ (0 the material's own), poissonRatio 0 to 0.49, criticalCompression and criticalStretch shares of 1 (snow), hardening (snow), bulkModulus Pa (slurry) (these five: own for the type's own value), viscosity Pa·s (slurry), surfaceTension N/m, liquidViscosity Pa·s (0 to 10000) and liquidDensity kg/m³ (1 to 25000, water 1000), interfaceTension N/m (0 to 10) and separation s (0 to 10) between parts of different particle density, keepFull on/off, keepFullStart and keepFullEnd a frame or auto (liquid); splash 0 calm to 1 lively; narrowBand 0 (off) or 2 to 16 voxels; cfl 0.5 to 16 voxels a step and maxSubsteps 1 to 64 steps a frame (liquid); method mls or positionBased (sand, snow, soil, slurry); iterations 1 to 64 (positionBased); value a number or none (with name); fillMesh on/off, takeFrom the Particles item, Material Body or cloth a liquid takes in (none for nothing) and takeBy the value that turns them into liquid (none for none). colorBy (a value's name, or none), colorLow and colorHigh [r, g, b] 0 to 1, colorFrom and colorTo numbers: the viewport shows the points from colorLow at colorFrom to colorHigh at colorTo by that value (only the drawing). preset fills the type and every material value: drySand, gravel, fineSand, packedSnow, powderSnow, wetSnow, crustySnow, dampSoil, wetSand, clay, slurry, mud, honey or water.
  - `name` (string): With attr:value: the simulation value's name, letters, digits and _ (stick, sleep, remove or one of your own); value none takes it away.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.shatter`** — Shatter a closed mesh: Voronoi pieces of it (seeds placed evenly or crowded around an impact point) become Dynamic mesh items under a new group, and every two pieces that share a cut face are glued by a Fixed Dynamics Constraint with a Break Force. Cut faces get the material Shatter Inside. The mesh is hidden. Adds a Dynamics Solver when the scene has none. One undo step.
  - `item` (integer): The mesh; default the selected one.
  - `preset` (string): A material to start from: glass, ceramic, ice, concrete or stone (pieces, pattern, break force and density); other arguments win.
  - `pieces` (integer): How many pieces, 2 to 500; default 20.
  - `seed` (integer): Another seed gives other pieces; default 1.
  - `pattern` (string): uniform (default): pieces of about one size; impact: small pieces around impact, large ones away from it.
  - `impact` (any): Where the impact pattern crowds its pieces: [x, y, z] in metres (world), or hit: where the mesh is first hit hard when the scene is simulated (sets pattern impact); default the mesh's middle.
  - `glue` (boolean): Bond neighbouring pieces; default true.
  - `breakForce` (any): The bonds' Break Force: newtons of impact past the body's weight, or none to never break; default 500.
  - `minVolume` (number): Leave out pieces smaller than this share of the mesh's volume, 0 to 0.5; default 0.0001.
  - `levels` (integer): Secondary Shatter: 1 to 3; each level past the first breaks every piece again into subPieces bonded pieces, glued twice as strongly; default 1.
  - `subPieces` (integer): How many pieces each piece breaks into on a deeper level, 2 to 50; default 6.
  - `crumbs` (integer): Grains thrown off where a bond breaks (a Particles item with a Bond Breaks emitter), 0 to 1000; default 0 (none).
- **`operandi.physics.smoke.add`** — Add a Smoke Domain: a VDB Volume item whose box (Size wide and deep around it, Size high above it) the Dynamics Solver fills with smoke, heat and fire from the smoke sources. Every simulated frame is written as a .vdb file the volume shows. Adds a Dynamics Solver when the scene has none. One undo step.
  - `position` (array): [x, y, z] in metres (world) for the middle of the domain's floor; default under the selected item, else the origin.
- **`operandi.physics.smoke.export`** — Write every simulated frame of the selected (or given, or every) Smoke Domain as an OpenVDB file sequence with density, temperature, flame and fuel grids: folder/<domain>/<domain>.0042.vdb. The scene doesn't change.
  - `folder` (string, required): The folder the .vdb files go into, one subfolder per domain.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.smoke.remove`** — Take the smoke settings off the selected (or given) Smoke Domains and sources; a domain stays a VDB Volume. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.smoke.set`** — Set one setting of the selected (or given) Smoke Domains. One undo step.
  - `attr` (string, required): enable, solver, voxelSize, size, buoyancy, weight, fade, cooling, swirl, collide, closedFloor, grow, ignition, burnMode, burnRate, flameHeat, flameSmoke, expansion, richLimit, flameLife, flameSpeed, substeps, cfl or maxSubsteps.
  - `value` (any, required): The new value: a number, on/off, [x, y, z] (size, m), or an item id (solver; none for the first). voxelSize m; buoyancy m/s² per kelvin; weight m/s² per density; fade and cooling share lost per second; ignition and flameHeat kelvin; burnMode proportional (burnRate is the share of the fuel burnt a second) or fixed (burnRate units a second); expansion 0 to 50 (gas made per unit of fuel burnt); richLimit the fuel too thick to burn, 0 (none) to 10000; flameLife seconds the flame lasts, 0 (only where fuel burns) to 10; flameSpeed metres a second the flame moves on through fuel beside it, 0 (it catches only from the hot air) to 20; substeps the fewest and maxSubsteps the most steps a frame (1 to 64); cfl 0.5 to 16 voxels a step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.smoke.source`** — Make the selected (or given) meshes or locators smoke sources (type:fire: fuel that burns once hot). A mesh emits from a shell around its surface, a locator from a ball. Adds a Smoke Domain under the first when the scene has none, and a Dynamics Solver. One undo step.
  - `type` (string): smoke (default) or fire (fuel that burns).
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.smoke.sourceSet`** — Set one setting of the selected (or given) smoke and fire sources. One undo step.
  - `attr` (string, required): enable, domain, density, temperature, fuel, velocity, radius, thickness, start, end, emitFrom, inherit or byValue.
  - `value` (any, required): The new value: a number, on/off, [x, y, z] (velocity, m/s in the item's space), an item id (domain; none for every domain; emitFrom: a simulated Particles item, Material Body, cloth or rigid body, none for the source itself), or a frame or auto (start, end). density and fuel per second, temperature kelvin above ambient, radius and thickness m, inherit 0 to 1; byValue a simulation value's name (each element of what it emits from emits as much as that value, 0 to 1) or none.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.surface.add`** — Add a Particle Surface around each selected (or given) Particles item, sand, snow, soil or liquid mesh, or any mesh's points: a new mesh item that shows a closed, smooth surface around the simulated particles at every frame (a field from the particles, meshed on a voxel grid), so it renders, exports and freezes like any mesh. Radius and Voxel Size start from the source's particle size; the polygons take the source's material. Selects the new surface. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.surface.freeze`** — Freeze the selected (or given) Particle Surfaces: the surface shown at the current frame becomes the item's own mesh and the item stops following the particles. Simulates up to the current frame when it isn't cached. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.surface.set`** — Set one setting of the selected (or given) Particle Surfaces. One undo step.
  - `attr` (string, required): enable, source, radius, voxelSize, reach, smoothing, useSizes, material, pointSmoothing, blobShape or stretch.
  - `value` (any, required): The new value: a number, on/off, an item id (source), a material name or round/stretched (blobShape). SI units: radius and voxelSize m; reach is a multiple of the radius (1 to 8); smoothing is a pass count (0 to 50); pointSmoothing 0 to 1 (how far each particle moves to its neighbours' mean); stretch 1 to 8 (how much longer than wide a stretched blob may get).
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.whitewater.add`** — Add a Whitewater for each selected (or given) liquid (a material body of type Liquid): a new mesh item that shows spray, foam and bubbles as points at every simulated frame. They are made from the liquid's own frames where it traps air, breaks at a wave crest or runs fast, and never act back on the liquid, so changing a Whitewater leaves the liquid's frames as they are and only the whitewater is made again. Each point's member says which kind it is (0 spray, 1 foam, 2 bubble), so a Replicator on the item can show each kind as another mesh. Selects the last one added. One undo step.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.whitewater.set`** — Set one setting of the selected (or given) Whitewater items. One undo step.
  - `attr` (string, required): enable, source, waveCrestRate, trappedAirRate, waveCrestFrom, waveCrestTo, trappedAirFrom, trappedAirTo, speedFrom, speedTo, foamLifetimeFrom, foamLifetimeTo, buoyancy, bubbleDrag, sprayDrag, maxParticles, seed, colorBy, colorLow, colorHigh, colorFrom or colorTo.
  - `value` (any, required): The new value: a number, on/off or an item id (source: a liquid). SI units: the rates are particles a voxel makes a second (0 to 100000); the From and To of trappedAir and speed are m/s; waveCrest From and To are a crest's sharpness (0 flat, about 3 a thin sheet's edge); foamLifetime seconds; buoyancy times gravity (-100 to 100); the drags 1/s; maxParticles at most 16000000. A From above its To moves the To with it, and the other way round.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.world.add`** — Add a World item: a new mesh item that runs a simulation of the given kind in a Dynamics Solver (the scene's first) and shows what it makes at every simulated frame, points or a mesh in place of its own, or values on the items it reads as weight maps. It reads the selected (or given) items. Selects it. One undo step.
  - `kind` (string, required): The kind of simulation, by its name in this build (operandi.physics.query lists the World items and their kinds).
  - `links` (any): The items it reads: an item id or a list of them; default the selected items.
- **`operandi.physics.world.set`** — Set one setting of the selected (or given) World items: their own (enable, solver, links) or one of their kind's settings. One undo step.
  - `attr` (string, required): enable, solver, links, or the name of one of its kind's settings.
  - `value` (any, required): The new value: on/off for enable, a Dynamics Solver's id (or null for the scene's first) for solver, an item id or a list for links; for a setting, the value as its kind reads it (a number, a word, a list), or null to take the kind's default again.
  - `item` (integer): The item; default the selected items.
- **`operandi.physics.simulate`** — Simulate every Dynamics Solver from its start to its last frame (or to frame), filling the simulation cache. The scene itself doesn't change and nothing is undone; the cache is saved beside the scene as <scene>.opsim.
  - `frame` (integer): Simulate up to this frame; default each solver's last.
- **`operandi.physics.cancel`** — Stop the Simulate that is running in the window (playback too, when that started it): the frames done are kept, and simulating again goes on from there. No arguments.
- **`operandi.physics.clearCache`** — Forget every simulated frame of every Dynamics Solver; bodies show their setup poses until simulated again. No arguments.
- **`operandi.physics.bake`** — Write the cached motion of every dynamic body (or item) as thinned linear position and rotation keys, and make the baked bodies kinematic. One undo step. Simulate first.
  - `item` (integer): Only this body; default every dynamic body.
- **`operandi.physics.query`** — Read the Dynamics Solvers (settings, frame range, cache: valid, stale and missing frames, problems), every physics body's settings (goal included), every Dynamics Constraint (with whether it has broken by the current frame), every Dynamics Force, every Particles item (with how many particles it shows) and every Particle Emitter as JSON. No arguments.
- **`operandi.physics.points`** — Read the simulated points of a Particles item, Material Body or liquid at a frame (default the current one), from the cache: how many, their box, average place and speed, each value's range and average, and every point (position, velocity, values; world space), as JSON.
  - `item` (integer): The item; default the selected one.
  - `frame` (integer): The frame; default the current one.
  - `every` (integer): List every nth point; default 1.
  - `limit` (integer): List at most this many points; default 1000, 0 for the summary only.
- **`operandi.physics.rules`** — Read every rule of every Dynamics Solver whose Target is the item: its solver, index (as rule.set and rule.remove take it), enable, when, set, to and everySubstep, as JSON.
  - `item` (integer): The item; default the selected one.
- **`operandi.physics.events`** — Read every event of the simulated frames of every Dynamics Solver: impacts (two bodies that start touching at least minImpulse hard, with the place) and constraints that broke, by solver and frame, as JSON.
  - `minImpulse` (number): Leave out impacts softer than this, N·s; default 1.
- **`operandi.acs.rigAdd`** — Add a character rig with the chosen preset’s guides, height tall, standing at position facing +Z. One undo step; the rig is selected.
  - `preset` (string): biped (default: the ACS3 Biped), bipedGame, bipedUnreal, bipedAdv, retargetBiped, retargetBipedGame, retargetBipedUnreal (ACS3's Retarget Biped and its face-less variants), quadruped, rex, car (path-driven vehicle) or simpleBiped (the 15-guide biped of older scenes).
  - `name` (string): The root’s name (defaults to the preset label).
  - `height` (number): Reference size: the character's height in metres (default 1.8; use 5 for the Car preset's original scale).
  - `position` (string): Where its feet stand, x,y,z (default 0,0,0).
- **`operandi.acs.bind`** — Bind the meshes (items, default the selected meshes) to the rig's skeleton from its root joint, one undo step; the rig goes to the Form context. Takes operandi.skin.bind's options (type heat by default, falloff, segments, limitWeights, weightsPerVertex, minimumWeight, dualQuaternion).
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Mesh item ids, comma separated (default the selected meshes).
  - `type` (string): rigid, distance, visible or heat (default heat).
  - `falloff` (string): low, medium (default) or high.
  - `limitWeights` (boolean): Keep at most weightsPerVertex joints a point (default false).
  - `weightsPerVertex` (integer): 1 to 8 (default 4).
  - `dualQuaternion` (boolean): The skin blends by dual quaternions (default false).
- **`operandi.acs.meshAssign`** — Add the meshes (items, default the selected meshes) to the rig's bind meshes; rig items are refused. One undo step; Bind with nothing selected binds the ones not yet bound.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Mesh item ids, comma separated (default the selected meshes).
- **`operandi.acs.meshUnassign`** — Take the meshes (items, default the selected meshes) off the rig's bind meshes, one undo step. A bound mesh is refused unless autoUnbind, which unbinds it first (keeping its weight maps).
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Mesh item ids, comma separated (default the selected meshes).
  - `autoUnbind` (boolean): Unbind bound meshes first (default false).
- **`operandi.acs.unbind`** — Unbind the meshes (items, default the selected meshes bound to the rig), one undo step in the Form context. keepMaps true (default) leaves the weight maps so Bind from Maps can bind again as it was.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Mesh item ids, comma separated (default the selected bound meshes).
  - `keepMaps` (boolean): Keep the weight maps (default true).
- **`operandi.acs.bindFromMap`** — Bind the meshes (items, default the selected meshes) to the rig's joints using their own weight maps, one undo step in the Form context: each joint takes the map given in map, else the map named like the joint, else like its role (case ignored); empty maps and joints with no map are left out. operandi.acs.bindMap shows the matches first.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Mesh item ids, comma separated (default the selected meshes).
  - `map` (string): role=map (or joint name=map) pairs, comma separated, for maps named otherwise; role= (empty) gives the joint no map.
- **`operandi.acs.bindMap`** — Read the bind map of item (default the selected mesh): rig, item, bound, and joints (role, joint id, name, map or null). map takes the same pairs as Bind from Maps.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): role=map pairs to try first, comma separated.
- **`operandi.acs.bindCopy`** — Copy the skin of from (default the selected mesh bound to the rig) to the meshes (items, default the other selected meshes), one undo step in the Form context: each keeps only the joints whose weight map it has with some weight. They join the rig's bind meshes.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `from` (integer): The bound mesh to copy from (default the selected bound mesh).
  - `items` (string): Mesh item ids, comma separated (default the other selected meshes).
- **`operandi.acs.bindTransfer`** — Sample the skin weight maps of from (default the selected mesh bound to the rig) onto the meshes (items, default the other selected meshes) in world space, then copy its bind, leaving out joints whose map came out empty; one undo step in the Form context. They join the rig's bind meshes.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `from` (integer): The bound mesh to transfer from (default the selected bound mesh).
  - `items` (string): Mesh item ids, comma separated (default the other selected meshes).
  - `method` (string): distance (nearest spot, default) or raycast (along each point's normal).
- **`operandi.acs.mirrorWeights`** — Rebuild the weights on the side away from from (default right) as the mirror image of that side across the rig root's YZ plane, one undo step in the Form context: a point takes, in each joint's map, the weight its mirror point has in the twin joint's map; centre joints mirror onto themselves. Meshes are items, default the selected meshes bound to the rig.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Mesh item ids, comma separated (default the selected bound meshes).
  - `from` (string): right (default) or left: the side copied.
  - `joints` (string): Only these joint roles (and their twins), comma separated.
  - `tolerance` (number): How close a point must be to its mirror spot, in metres (default 0.0001).
  - `symmetry` (string): position (default): mirror points by place; topology: by the mesh's connectivity, for a posed or uneven mesh whose sides are built alike.
- **`operandi.acs.optimize`** — Remove from the skins of the meshes (items, default the selected bound meshes, else every mesh bound to the rig) the joints whose weight map is missing or empty; the maps stay. One undo step in the Form context.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Mesh item ids, comma separated (default the selected bound meshes, else all).
- **`operandi.acs.selectDeforming`** — Select the joints of the rig with some weight on item (default the selected mesh), one undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `item` (integer): The bound mesh (default the selected one).
- **`operandi.acs.rigidAttach`** — Attach the items (default the selected items that aren't the rig's) to joint (an id or role, default the last selected joint) with a Transform constraint holding their rest offset, one undo step in the Form context. An item attached before moves to the new joint.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Item ids, comma separated (default the selected items).
  - `joint` (string): The joint: an id or a role such as head.C.base (default the last selected joint).
- **`operandi.acs.mergeRigid`** — Merge rigid meshes into a mesh bound to the rig, one undo step in the Form context: each one's polygons are added to it with full weight in its joint's map (the joint joins the skin if it wasn't in it), so it moves as before; the merged rigid meshes are deleted.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Rigid mesh ids, comma separated (default the selected rigid meshes, else all of the rig's).
  - `into` (integer): The bound mesh to merge into (default the shown resolution's first bound bind mesh).
- **`operandi.acs.detach`** — Detach the items (default the selected items) from the rig, one undo step in the Form context; each keeps its place.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `items` (string): Item ids, comma separated (default the selected items).
- **`operandi.acs.proxyAutoSetup`** — Cut each bound bind mesh (of the current resolution) into one mesh per joint (a polygon goes to the joint with the most weight on its points), attach each to its joint as a proxy, put them in a new resolution name and show it; one undo step in the Form context. The first time, the bind meshes go in a Default resolution.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `name` (string): The new resolution (default Proxy).
- **`operandi.acs.boxProxyAutoSetup`** — Make a box along each joint's bone to its first child joint, 0.3 of its length across, attach it to the joint as a proxy, put them in a new resolution name and show it; one undo step in the Form context.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `name` (string): The new resolution (default Box Proxy).
- **`operandi.acs.resolutionAdd`** — Add resolution name holding the meshes (items, default the selected meshes), one undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `name` (string, required): The resolution's name.
  - `items` (string): Mesh item ids, comma separated (default the selected meshes).
- **`operandi.acs.resolutionRemove`** — Remove resolution name, one undo step; if it was shown, every mesh shows.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `name` (string, required): The resolution's name.
- **`operandi.acs.resolutionRename`** — Rename resolution name to newName, one undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `name` (string, required): The resolution's name.
  - `newName` (string, required): Its new name.
- **`operandi.acs.resolutionSet`** — Show resolution name: meshes in other resolutions hide, meshes in none always show; no name shows every mesh. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `name` (string): The resolution (none: show every mesh).
- **`operandi.acs.resolutionAssign`** — Add the meshes (items, default the selected meshes) to resolution name, one undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `name` (string, required): The resolution's name.
  - `items` (string): Mesh item ids, comma separated (default the selected meshes).
- **`operandi.acs.resolutionUnassign`** — Take the meshes (items, default the selected meshes) out of resolution name, one undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `name` (string, required): The resolution's name.
  - `items` (string): Mesh item ids, comma separated (default the selected meshes).
- **`operandi.acs.build`** — Build the rig's bind skeleton from its guides under a Skeleton group, or move the existing joints onto the guides, one undo step in Setup mode. Joints keep their ids, so bound meshes keep their weights; joints a lower option count drops are deleted unless a mesh is bound to them.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.acs.context`** — Switch the rig's context: guide shows only its guides, the others its skeleton; every context but animate is Setup mode. A view state saved with the scene: not an undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `context` (string, required): assembly, guide, meshes, form or animate.
- **`operandi.acs.controllerMove`** — Move one of the rig's controllers by offset (a world x,y,z), one undo step. The joints it drives follow; moving the spine's Lower (spine.C.lower) or Upper (spine.C.upper) controller bends the vertebrae between them. Controllers show and pick in the Animate context.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string, required): The controller's id, the role of the joint it drives (spine.C.chest), or spine.C.lower / spine.C.upper.
  - `offset` (string, required): The world move x,y,z.
- **`operandi.acs.controllerScale`** — Set one of the rig's controllers' scale (a number, or x,y,z in its own axes), one undo step. On a Stretch controller (leg.L.stretch, arm.R.stretch, neck.C.stretch, head.C.stretch, root.C.stretch, spine.C.hipsStretch, spine.C.chestStretch) Z lengthens the part's bones and X and Y squash their thickness; Root Stretch scales the whole rig.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string, required): The controller's id or role (leg.L.stretch).
  - `scale` (string, required): The scale: one number for all three axes, or x,y,z.
- **`operandi.acs.controllerTurn`** — Turn one of the rig's controllers by angle (radians) about axis (a world direction, default 0,0,1) through its own centre, one undo step. The joint it drives, and the joints under that one, follow. Controllers show and pick in the Animate context.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string, required): The controller's id, the role of the joint it drives (arm.L.forearm), or spine.C.lower / spine.C.upper.
  - `axis` (string): The world axis x,y,z to turn about (default 0,0,1).
  - `angle` (number, required): How far to turn, in radians.
- **`operandi.acs.ikfk`** — Switch an arm or leg of the rig between IK and FK, one undo step. With match on (the default) the controllers being switched to first take the limb's current pose: FK controllers copy the IK pose, or the IK hand (or reverse foot) and pole move to the FK pose. In the Animate context only the active mode's controllers show.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `limb` (string): Limb module id, such as arm.L, leg.R, or frontLeg.L (defaults to the selected controller’s limb).
  - `to` (string): ik, fk or toggle (default toggle).
  - `match` (boolean): Match the pose before switching (default true).
- **`operandi.acs.panelSet`** — Set a channel of one of the rig's panel controllers, one undo step, keyed per Auto Key like any user channel. Leg and Arm panels: IKFKBlend, AutoSteppedBlending, IKStretching, SoftIK, IsolateOrientation, Thigh/Shin/Arm/Forearm AutoTwist and ManualTwist, MinimumTwist and MaximumTwist. Spine: StretchAmount, IsolateOrientation. Head and Eyes: Targeting, SteppedBlending, PinToTarget, TargetStretchAmount, IsolateOrientation. Shoulders: Targeting, PinToTarget, AutoStretchAmount. Base: CycleMode. Neck and fingers: IsolateOrientation, IndControllersVisible. Car Body: Offset, FrontWheelsPathOffset, EnableAutoBanking, AutoBankingStrength, MaximumAutoBankingAngle.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `panel` (string, required): The panel: its part (leg.L, arm.R, spine, neck, head, eyes, shoulder.L, base, thumb.L ...), its role (leg.L.panel) or its id.
  - `channel` (string, required): The channel's name (IKStretching).
  - `value` (string, required): The value: a number (0..1 for amounts), or true/false for IndControllersVisible.
- **`operandi.acs.animSpace`** — Set a controller's Animation Space, one undo step made in Setup. Dynamic adds a Space Switcher whose spaces are World and Default (the controller's parent), on Default, so nothing moves; Fixed removes the switcher and its keys. Build Skeleton makes the IK hands, reverse feet and pole vectors Dynamic.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string): The controller: its id or role (arm.L.ikHand); default the first selected controller.
  - `space` (string): fixed, dynamic or toggle (default toggle).
- **`operandi.acs.spaceSet`** — Switch a Dynamic controller's space, one undo step. The switch is compensated: the controller stays where it is and follows the new space from then on. When the space is Animated the switch is keyed (stepped) at the current frame, so earlier frames keep the old space.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string): The controller: its id or role (arm.L.ikHand); default the first selected controller.
  - `space` (string, required): world, default, a space number (0 World, 1 Default, 2 and up the added parents) or an added parent's name.
- **`operandi.acs.spaceAdd`** — Add a parent to a Dynamic controller's spaces and switch to it, one undo step, compensated (keyed when Animated). With no parent given, the item selected after the controller is the new parent. A parent it has already is just switched to.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string): The controller: its id or role (arm.L.ikHand); default the first selected controller.
  - `parent` (string): The new space: an item id, an item name or a controller role (default the item selected after the controller).
- **`operandi.acs.spaceRemove`** — Remove the space a Dynamic controller follows now, one undo step. World and Default can't be removed. When the space is Animated, the keys that chose it go and later choices renumber; otherwise the controller goes back to Default without moving.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string): The controller: its id or role (arm.L.ikHand); default the first selected controller.
- **`operandi.acs.spaceDefault`** — Make an item the Default space of a controller, one undo step made in Setup. The Space Switcher is made again with that item as Default (added spaces and the switcher's keys go), on Default, and the controller doesn't move.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string): The controller: its id or role (arm.L.ikHand); default the first selected controller.
  - `parent` (string): The new Default: an item id, an item name or a controller role (default the item selected after the controller).
- **`operandi.acs.spaceAnimated`** — Turn a Dynamic controller's space animation on or off, one undo step. On keys the Space Switcher at frame 0 (stepped), so every later switch is keyed and earlier frames keep their space. Off removes the switcher's keys and puts it back to its setup values (Default).
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string): The controller: its id or role (arm.L.ikHand); default the first selected controller.
  - `on` (boolean): true, false or toggle (default toggle).
- **`operandi.acs.guideFit`** — Fit the rig's guides to a character mesh (mesh, default the selected mesh), one undo step: the rig stands on the mesh's floor at its centre, its reference size becomes the mesh's height and the guides go to their places; with embed (default true) each guide moves into the middle of the mesh where it is (limb centres, head top, finger and toe tips). Best on a T-pose character facing +Z.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `mesh` (integer): The character's mesh item (default the selected mesh).
  - `embed` (boolean): Move guides into the mesh (default true).
- **`operandi.acs.guideMirror`** — Mirror the guides from one side to the other across the rig root's centre plane, one undo step. Centre guides go onto the plane.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `from` (string): left (default) or right.
- **`operandi.acs.guideMove`** — Move a guide (an id or a role such as leg.L.shin) to a world position, one undo step; its child guides move with it. With symmetry on, the other side's twin follows and a centre guide stays on the centre plane.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `guide` (string, required): The guide's id or role.
  - `position` (string, required): World position x,y,z.
- **`operandi.acs.guideReset`** — Put the rig's guides back at the Biped template for its reference size, relative to the root, one undo step. Guides deleted by hand are made again.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.acs.options`** — Set the rig's options, one undo step: spine (vertebrae: 2-15 on the ACS3 Biped, 1-8 on the Simple Biped), neck (1-4), upperArmTwist, forearmTwist, thighTwist, shinTwist (twist joints, both sides: 0-15, or 0-4 on the Simple Biped), symmetry (guide symmetry) and referenceSize (scales the guides about the root). A built skeleton rebuilds to the new counts.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `spine` (string): Vertebrae between the spine root and the chest (default 3), each with its own guide on the ACS3 Biped; more or fewer steps it, as for the other counts.
  - `neck` (string): Neck joints, 1 to 4 (default 1).
  - `upperArmTwist` (string): Upper arm twist joints (ACS3 Biped default 2).
  - `forearmTwist` (string): Forearm twist joints (default 2).
  - `thighTwist` (string): Thigh twist joints (default 2).
  - `shinTwist` (string): Shin twist joints (default 1).
  - `symmetry` (string): Guide symmetry (ACS-31): true, false or toggle.
  - `referenceSize` (number): The character's height in metres; guides scale to it.
- **`operandi.acs.query`** — Read rigs as JSON: root, name, preset, context, symmetry, referenceSize, options, modules (with their guides), guides, joints, controllers and spineRig (role, id, name, side, parent, world position, and posed: where the rig puts it now), panels (role, id and each channel's value), stretchScale (each stretch controller's scale), spaces (each Dynamic controller's role, switcher, current space, its spaces World, Default and added ones, and whether it is animated), boundMeshes, bindMeshes (id, name, bound) attach (attachments, resolutions and the shown resolution) and retarget (source, sourceName and links: role, controller, source, sourceName). rig limits it to one.
  - `rig` (integer): Only this rig.
- **`operandi.acs.retargetInit`** — Set the rig's retarget source to source (the root of another skeleton, default the selected item) and, unless autoLink is false, link its joints to the controllers by ACS3's name map (mixamorig:LeftArm, LeftUpLeg, lShldr ...; the source root drives the Root controller). Needs an ACS3 Biped with its skeleton built. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `source` (integer): The source skeleton's root item (default the selected item).
  - `autoLink` (boolean): Link joints to controllers by name (default true).
- **`operandi.acs.retargetAutoLink`** — Replace the rig's retarget links with ACS3's name matches on its source skeleton. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.acs.retargetLink`** — Link controller (an id or a role such as arm.L.forearm) to source joint source (an item in the source skeleton; none unlinks it). A source joint drives one controller, so its old link goes. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `controller` (string, required): The controller: an item id or a role (arm.L.forearm, root.C.main).
  - `source` (string, required): A joint of the source skeleton (item id), or none.
- **`operandi.acs.retargetClearLinks`** — Remove every retarget link of the rig. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.acs.retargetBake`** — Key the rig's linked controllers on every frame from from to to (default the current range): each takes its source joint's turn since the rest pose (world space), and the Root controller puts the hips where the source's root goes, scaled by hip height; with solve fullBody (the default) the arms and legs then bend so the feet follow the source's (scaled the same) and the hands reach as far as the source's. Rotation keys on every linked controller and position keys on the Root only; those channels' old keys go. The arms and legs switch to FK. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `from` (integer): First frame (default the current range's start).
  - `to` (integer): Last frame (default the current range's end).
  - `solve` (string): fullBody (default: then the arms and legs bend so the hands and feet reach the source's) or rotations (turns only).
- **`operandi.acs.retargetReduceKeys`** — Remove keys from the channels a retarget bake writes wherever the curve stays within tolerance of every original key (default 0.0017: 0.1 degree, 0.1 mm). One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `tolerance` (number): Largest change allowed, radians or metres (default 0.0017).
- **`operandi.acs.retargetCleanUp`** — Remove the rig's retargeting (source and links). Baked keys stay. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.acs.retargetMapSave`** — Write the rig's retarget links to filename as JSON: each controller role with its source joint's name. Changes nothing in the scene.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `filename` (string, required): The map file to write (.json).
- **`operandi.acs.retargetMapLoad`** — Read a retarget map file and link each controller it names to the source joint of that name (exactly, else by ACS3's name key). Replaces the rig's links. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `filename` (string, required): The map file to read.
- **`operandi.acs.retargetSkeletonAttach`** — Attach the rig's retarget skeleton, one undo step in the Form context: each mapped controller turns by its retarget joint's turn away from rest (the Root also moves with it), times the Retargeting panel's Blending and the part's weight; the controllers keep their own keys on top. Attaching again measures rest anew.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.acs.retargetSkeletonDetach`** — Detach the rig's retarget skeleton, one undo step in the Form context: the controllers go back to their own keys only.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.acs.presetSave`** — Write a preset of kind guide (every guide's channels and the reference size), pose (the selected controllers' channels, or all controllers' when none is selected) or action (every keyed controller channel's curve) to filename. Changes nothing in the scene.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `kind` (string, required): guide, pose or action.
  - `filename` (string, required): The .rigpreset file to write.
- **`operandi.acs.presetLoad`** — Load a .rigpreset file (or an ACS3 pose or action .lxp, matched to the controllers by name) onto the rig, one undo step. A guide preset places the guides (Setup mode) and sets the reference size; a pose preset sets and keys the controllers at the current time, mirrored when mirror is true (auto: when a one-sided pose loads onto a selected controller of the other side); an action preset replaces its channels' curves.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `filename` (string, required): The .rigpreset (or ACS3 .lxp pose or action) file to read.
  - `mirror` (string): Pose presets: auto (default), true or false.
- **`operandi.muscle.add`** — Add a muscle: a mesh item with a Muscle step running from start to end (any two items; default the first two selected, or two new locators 30 cm apart when nothing is selected). Its Rest Length is their distance now. One undo step; the muscle is selected.
  - `start` (integer): The item the muscle starts at (default the first selected item).
  - `end` (integer): The item it ends at (default the second selected item).
- **`operandi.muscle.addArmMuscles`** — Add a bicep and a tricep to each arm of an ACS3 Biped whose skeleton is built, in a Muscles group under the rig, mirrored left and right, and attach them to every mesh bound to the rig. Arms that already have theirs are left alone. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.muscle.addBodyMuscles`** — Add a bicep, tricep, forearm top and underside, front and back thigh, calf, pectoral, deltoid, trapezius, lat, glute, abs, neck and jaw muscle to each side of an ACS3 Biped whose skeleton is built, in a Muscles group under the rig, sized to the rig, mirrored left and right, colliding with each other, and attach them to every mesh bound to the rig. Muscles that are already there are left alone, so it never makes doubles. One undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
- **`operandi.muscle.attach`** — Make a mesh ride muscles: adds them to the mesh's Muscle Push step, made right after its skin step the first time. Muscles it already has are left alone. One undo step.
  - `item` (integer): The mesh to push (default the last selected mesh that isn't a muscle).
  - `muscles` (string): Muscle item ids, comma separated (default the selected muscles).
- **`operandi.muscle.mirror`** — Make each muscle's twin on the other side of its rig (the world's X = 0 without a rig): the same values between the mirrored Start and End. A twin that already exists (the same name with _L and _R swapped) is updated instead, and its anchors moved. A new twin is attached to the meshes the muscle pushes. One undo step.
  - `item` (integer): One muscle item (default the selected muscles).
  - `muscles` (string): Muscle item ids, comma separated (default the selected muscles).
- **`operandi.muscle.query`** — Read muscles as JSON: muscles (item, name, op, values, length, start and end in world space, fatness, restRadius and radius at the middle, points; or problem) and skins (item, name, op, muscles, reach, strength, weightMap, afterSkin). item limits it to one.
  - `item` (integer): Only this item.
- **`operandi.muscle.setRest`** — Set the Rest Length of the muscles (items, default the selected muscles) to the distance between their Start and End now. One undo step.
  - `items` (string): Muscle item ids, comma separated (default the selected muscles).
- **`operandi.weight.adjust`** — Change a weight map over the points, one undo step: additive (default) adds weight (negative lowers), off sets it; normalize lowers the other maps so totals stay at most 100%.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `points` (string): Point indices, comma separated (default the points of the selected points, edges or polygons, else all).
  - `weight` (number, required): The amount (0-1; negative lowers when additive).
  - `additive` (boolean): Add (default true) or set.
  - `normalize` (boolean): Keep totals at most 100% by lowering the other maps.
- **`operandi.weight.isolate`** — Remove the map's values outside the points (default the selected points), one undo step.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `points` (string): Point indices, comma separated (default the points of the selected points, edges or polygons, else all).
- **`operandi.weight.merge`** — Add map from into map into (default the selected map), capped at 1, and remove from unless remove is false; one undo step.
  - `item` (integer): The mesh (default the selected one).
  - `from` (string, required): The map merged in.
  - `into` (string): The map it goes into (default the selected one).
  - `remove` (boolean): Remove from afterwards (default true).
- **`operandi.weight.mirror`** — Mirror every weight map (or map) across axis (default X) from the + side to the − side (from:minus the other way), matching points by position within tolerance, _L/_R maps swapped; one undo step.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `axis` (string): X (default), Y or Z.
  - `from` (string): plus (default) or minus: the side copied.
  - `tolerance` (number): Matching distance (default 0.0001).
  - `suffixPlus` (string): Default _L.
  - `suffixMinus` (string): Default _R.
- **`operandi.weight.normalize`** — Scale each point's weights (the skin's joint maps on a bound mesh, else every weight map) to add up to 1, over the points (default selected, else all); one undo step.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `points` (string): Point indices, comma separated (default the points of the selected points, edges or polygons, else all).
- **`operandi.weight.query`** — Read weight maps as JSON: item, maps, skin (its joint maps), selected; with map, values (point: weight) or with vertex its value; with vertex alone, weights (map: weight) and total.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `vertex` (integer): A point index.
- **`operandi.weight.set`** — Set map's value at points to value (0-1), or erase:true removes it; normalize lowers the other maps; one undo step.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `points` (string, required): Point indices, comma separated.
  - `value` (number): 0 to 1.
  - `erase` (boolean): Remove the value (no weight at all).
  - `normalize` (boolean): Keep totals at most 100%.
- **`operandi.weight.smooth`** — Blur the map once over the points (default selected, else all): each moves amount (default 0.5) of the way to its neighbours' mean; one undo step.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `points` (string): Point indices, comma separated (default the points of the selected points, edges or polygons, else all).
  - `amount` (number): 0 to 1 (default 0.5).
- **`operandi.weight.split`** — Split map by the side of axis (default X): + side into map_L, − side into map_R, points on the plane half to each; removes the map unless remove is false; one undo step.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `axis` (string): X (default), Y or Z.
  - `remove` (boolean): Remove the original (default true).
  - `suffixPlus` (string): Default _L.
  - `suffixMinus` (string): Default _R.
- **`operandi.weight.transfer`** — Copy every weight map (or map) of mesh from onto this mesh's points (default selected, else all): each takes the nearest source point's weights in world space; one undo step.
  - `item` (integer): The mesh (default the selected one).
  - `map` (string): The weight map (default the selected one).
  - `points` (string): Point indices, comma separated (default the points of the selected points, edges or polygons, else all).
  - `from` (integer, required): The source mesh item.
- **`operandi.eval.graph`** — Read the evaluation graph as JSON: nodes (id, kind time/channel/field/transform/shownMesh, item, name, label, dirty) and edges [from, to] (to reads from). item limits it to one item's nodes and the edges touching them.
  - `item` (integer): Only this item's nodes.
- **`operandi.render.frameRange`** — Render frames start..end (default the current range) with Cycles into folder (default the project's renders/) as <name>_0000.png; needs the running app. operandi.anim.query reports progress (job).
  - `start` (number): First frame (default the current range's).
  - `end` (number): Last frame (default the current range's).
  - `range` (string): current (default) or scene: which range start and end default to.
  - `folder` (string): Folder to write to.
  - `name` (string): File name before the frame number (default Render).
  - `samples` (integer): Samples per pixel (default the render settings').
  - `width` (integer): Width in pixels (with height).
  - `height` (integer): Height in pixels (with width).
  - `camera` (integer): Camera item (default the render camera).
- **`operandi.render.cancelRange`** — Stop the running frame range render or playblast. No arguments.
- **`operandi.view.playblast`** — Record frames start..end (default the current range) of the active 3D view, or through camera (render or an id) at its render size, times scale, to folder (default the project's renders/) as name (tokens <scene> <camera> <date> <time> <v>; never overwrites), then open it unless open is false; needs the running app.
  - `start` (number): First frame.
  - `end` (number): Last frame.
  - `range` (string): current (default) or scene.
  - `camera` (string): view (default: the view as it is), render (the render camera) or a camera's id: the movie is that camera's render picture.
  - `width` (number): Picture width in pixels (with height; default the camera's render size, or the view's).
  - `height` (number): Picture height in pixels (with width).
  - `scale` (number): Multiplier on the picture size, 0.05 to 4 (default 1).
  - `folder` (string): Folder to write to.
  - `name` (string): Name template (default <scene>_<camera>_v<v>; <v> is the next free version).
  - `open` (boolean): Open the result in the system player after (default true).
  - `format` (string): mp4 (default; also movie), mov (ProRes) or images (a PNG sequence). A movie needs ffmpeg; without it the images are kept.
  - `keep` (boolean): Keep the frames in <name>_frames beside the movie (default false).
  - `step` (number): Record every step-th frame, 1 to 100 (default 1); the movie plays at the scene rate divided by it.
  - `alpha` (boolean): Transparent background (default false). Use mov or images and a GPU-backed 3D view with a built-in shading style. MOV uses ProRes 4444 when available.
  - `burnIn` (boolean): Burn the frame number into the movie's lower left corner (default false; needs ffmpeg's drawtext, skipped with a note when it has none).
- **`operandi.acs.standardize`** — Save <scene><suffix>.opscene beside the saved scene and leave the open scene unchanged. Remove the selected Auto Rig's record while keeping its joints, controllers, constraints, IK and skin.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `suffix` (string): Append to the scene name (default _std).
  - `delGuide` (boolean): Delete the rig's guides and Guides group (default true).
- **`operandi.acs.skeletonBake`** — Bake the evaluated bind joints into a separate plain joint hierarchy. The Unreal presets apply export names and orientation offsets. Each whole frame in the inclusive range is keyed, in one undo step.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `preset` (string): none (default), unrealBiped or unrealRetargetBiped.
  - `start` (number): First frame (default the rig's first key, or 0).
  - `end` (number): Last frame (default the rig's last key, or 1).
- **`operandi.acs.moduleAdd`** — Add a module of kind with new guides above its socket (or at at), one undo step made in Setup. Build Skeleton then makes its joints and controller. Spines, arms and legs come from duplicating or mirroring one the rig has.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `kind` (string, required): std.joint, std.advJoint, std.aimAtJoint or std.fkChain.
  - `name` (string, required): Its name: letters and digits, starting with a letter (tail).
  - `side` (string): center (default), left or right.
  - `plug` (string): The module it plugs into (spine.C); default none (a root module).
  - `socket` (string): The socket it plugs into (default that module's end: a chain's end, a limb's last joint).
  - `count` (integer): A chain's segments, 1 to 16 (default 1).
  - `controller` (boolean): Whether it gets FK controllers (default true).
  - `at` (string): x,y,z world place of its first guide (default above its socket).
- **`operandi.acs.moduleDelete`** — Delete a module with its submodules and guides, one undo step made in Setup. A right (lead side) module takes its left mirror twin along, as in ACS3; modules plugged into it are disconnected. Build Skeleton then removes its joints and controllers.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `module` (string, required): The module's id: name.side (arm.L, neck.C).
- **`operandi.acs.moduleDuplicate`** — Duplicate a module and its submodules, one undo step made in Setup. The copy is named after it with a number (index2) and its guides move by offX, offY, offZ.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `module` (string, required): The module's id: name.side (arm.L, neck.C).
  - `offX` (number): Guide offset X in metres (default -0.1).
  - `offY` (number): Guide offset Y in metres (default 0).
  - `offZ` (number): Guide offset Z in metres (default 0.1).
- **`operandi.acs.moduleMirror`** — Copy a left or right module and its submodules to the other side, guides mirrored across the rig's X = 0 plane, one undo step made in Setup. Plugs into sided modules go to their twins. With symmetry true the two become mirror twins. Centre modules don't mirror.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `module` (string, required): The module's id: name.side (arm.L, neck.C).
  - `symmetry` (boolean): Link the copy and the original as mirror twins (default false).
- **`operandi.acs.moduleRename`** — Rename a module, one undo step made in Setup. Its guides, joints and controllers keep their items and take the new name in their roles; plugs, owners and twins naming it follow. Built-in features (IK, stretch, panels) find the Biped's arms, legs and spine by their names, so renaming those turns their features off.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `module` (string, required): The module's id: name.side (arm.L, neck.C).
  - `name` (string, required): The new name: letters and digits, starting with a letter.
- **`operandi.acs.moduleSet`** — Set one or more properties of a module, one undo step made in Setup: side (with its submodules), count (a chain's segments; it then stops following the rig-wide option), controller, plug (another module, or none) and socket. Build Skeleton applies them.
  - `rig` (integer): The rig's root (default the selected rig, else the newest).
  - `module` (string, required): The module's id: name.side (arm.L, neck.C).
  - `side` (string): center, left or right.
  - `count` (integer): A chain's segments, 1 to 16.
  - `controller` (boolean): Whether it has FK controllers.
  - `plug` (string): The module it plugs into, or none.
  - `socket` (string): The socket it plugs into.
- **`operandi.acs.guideFlip`** — Flip the first guide of a Quadruped or Rex FK chain. Build Skeleton applies its new direction.
  - `rig` (integer): Rig root item id (default: selected or newest rig).
  - `module` (string): FK chain module id, for example tail.C or tail2.C.
- **`operandi.acs.eyelids`** — Add or remove both eyelid modules, one undo step. On a built rig this updates the skeleton and the eye panels.
  - `rig` (integer): Rig root id (defaults to the selected rig).
  - `enabled` (boolean): True adds eyelids, false removes them. Omit to toggle.
- **`operandi.acs.muscleDeform`** — Add or remove the muscle's deformation tip and skin eligibility, one undo step. Select the muscle, or specify its module id.
  - `rig` (integer): Rig root id (defaults to the selected rig).
  - `module` (string): Muscle module id, such as pectoralisMajor.L.
  - `enabled` (boolean): True enables deformation, false disables it. Omit to toggle.
- **`operandi.acs.carSetPathFromMesh`** — Copy a mesh containing a curve into the built Car's internal path mesh, preserving the source and its world geometry. The first curve supplies the route. One undo step.
  - `rig` (integer): The Car rig's root (default the selected Car, else the newest Car).
  - `mesh` (integer): The source mesh (default the first selected mesh).
- **`operandi.acs.carSelectPathMesh`** — Add the built Car's internal path mesh to the item selection.
  - `rig` (integer): The Car rig's root (default the selected Car, else the newest Car).
- **`operandi.acs.carRearAxles`** — Set the Car's rear axle count. A built skeleton updates in the same undo step. Removing joints in use by a skin is refused.
  - `rig` (integer): The Car rig's root (default the selected Car, else the newest Car).
  - `count` (integer or string, required): Rear axle count (zero or more), more or fewer.
- **`operandi.acs.carFrontAxle`** — Add or remove the Car's front axle. A built skeleton updates in the same undo step. Removing joints in use by a skin is refused.
  - `rig` (integer): The Car rig's root (default the selected Car, else the newest Car).
  - `enabled` (boolean or string, required): True, false, or toggle.
- **`operandi.acs.rootMotion`** — Add or remove the Base root-motion controller and bind joint in one undo step. Rebuilds a built rig.
  - `rig` (integer): Rig root item id (default: selected or newest rig).
  - `on` (boolean, required): True adds root motion, false removes it.
- **`operandi.acs.namingScheme`** — Rename the Auto Rig's items in one undo step.
  - `rig` (integer): Rig root id (defaults to selected or newest rig).
  - `scheme` (string, required): standard or alternate.
- **`operandi.acs.colorScheme`** — Set the palette used by the Auto Rig's guides and controllers.
  - `rig` (integer): Rig root id (defaults to selected or newest rig).
  - `scheme` (string, required): rbstd, rbdrk, rbvvd, rgstd, rgdrk, ymono or default.
- **`operandi.acs.itemColor`** — Set an item colour by its palette identifier, or clear the override.
  - `item` (integer): Guide or controller id (defaults to first selected item).
  - `color` (string, required): Palette colour id, such as ctrl1Wire or guide1, or none.
- **`operandi.acs.clayAutoSetup`** — Build Rig Clay polygon regions in one undo step.
  - `rig` (integer): Rig root id (defaults to the selected rig).
  - `mesh` (integer): One rig mesh (defaults to the selected meshes or the current resolution).
  - `source` (string): Default (weights and attachments), weights, attachments, or selectionSets.
  - `symmetry` (string): None (default), axis (local X), or topological.
- **`operandi.acs.clayAssign`** — Assign polygons to a Rig Clay region in one undo step.
  - `rig` (integer): Rig root id (defaults to the selected rig).
  - `mesh` (integer): Rig mesh (defaults to the selected meshes).
  - `polygons` (array of integers): Zero-based polygon indices (defaults to the polygon selection).
  - `module` (string): Module id, such as arm.L.
  - `controller` (string): Controller role, such as arm.L.hand, in place of a module.
  - `symmetry` (string): None (default), axis (local X), or topological.
- **`operandi.acs.clayClear`** — Clear a Rig Clay polygon region in one undo step.
  - `rig` (integer): Rig root id (defaults to the selected rig).
  - `mesh` (integer): Limit clearing to this rig mesh (defaults to every rig mesh).
  - `module` (string): Module id, such as arm.L.
  - `controller` (string): Controller role, such as arm.L.hand, in place of a module.
  - `symmetry` (string): None (default), axis, or topological. Axis and topological also clear the twin region.
- **`operandi.acs.clayMode`** — Turn Rig Clay viewport picking on or off for the open scene.
  - `enabled` (boolean): True enables Rig Clay, false disables it. Omit to toggle.
- **`operandi.key.offset`** — Move the selected keys by frames in time and by value, one undo step (GE-40/45).
  - `frames` (number): Frames to move by (default 0).
  - `value` (number): Value to add (default 0).
  - `link` (boolean): Related keys (X/Y/Z, R/G/B) at the same times move in time too (GE-42).
- **`operandi.key.transform`** — Transforms the selected keys at once, one undo step: times scaled around a pivot then moved, values the same (GE-44 Box Scale, GE-40/43).
  - `frames` (number): Frames to move by (default 0).
  - `value` (number): Value to add (default 0).
  - `timeFactor` (number): Time scale (default 1).
  - `timePivot` (number): Frame to scale time around (default 0).
  - `valueFactor` (number): Value scale (default 1).
  - `valuePivot` (number): Value to scale around (default 0).
- **`operandi.key.dropCopies`** — Drops copies of the selected keys on every frame along a drag, values moving evenly (GE-31 Ctrl+Shift+drag).
  - `frames` (number, required): Frames dragged (negative: earlier).
  - `value` (number): Value change at the end (default 0).
- **`operandi.curve.retime`** — Stretches timing between two frames so one frame lands on another; keys between follow (GE-X5 retime).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `low` (number, required): Fixed frame before.
  - `high` (number, required): Fixed frame after.
  - `from` (number, required): The frame that moves.
  - `to` (number, required): Where it lands.
- **`operandi.curve.saveEnvelope`** — Saves channels' curves as an envelope preset file (GE-83).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `path` (string, required): The .openvelope file to write.
- **`operandi.curve.applyEnvelope`** — Puts an envelope preset's curves on channels from a frame (GE-83).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `path` (string, required): The .openvelope file.
  - `frame` (number): Start frame (default the current frame).
- **`operandi.key.setValue`** — Sets, adds to or multiplies the selected keys' values (GE-71 Set Value).
  - `value` (number, required): The value.
  - `mode` (string): set (default), add or multiply.
- **`operandi.key.scaleValue`** — Scales the selected keys' values around a value (GE-43).
  - `factor` (number, required): Factor.
  - `pivot` (number): The value to scale around (default 0).
- **`operandi.key.setFrame`** — Puts the selected keys at a frame (the earliest there, spacing kept), or moves them by frames (GE-71 Set Frame).
  - `frame` (number, required): Frame (or frames to move by with relative).
  - `relative` (boolean): Move by frame instead of to it.
- **`operandi.key.handle`** — Sets the selected keys' in or out handle: slope (value per frame) and/or weight; that side becomes Manual, a unified key's other side follows the slope (GE-50/53).
  - `side` (string): in or out (default out).
  - `slope` (number): Slope, value per frame.
  - `weight` (number): Weight 0.01-3 (1 is the plain length).
- **`operandi.key.break`** — Breaks the selected keys' handles so each side moves alone (GE-51). No arguments.
- **`operandi.key.unify`** — Unifies the selected keys' handles into one line (GE-51). No arguments.
- **`operandi.key.autoHandles`** — Puts the selected keys' handle weights back to Auto; with slopes:true their slopes too (GE-51/52).
  - `slopes` (boolean): Slopes back to Auto as well.
- **`operandi.key.add`** — Adds a key on a channel at a time and value (GE-31); the curve's own value when value is left out.
  - `channel` (string, required): item:name.
  - `frame` (number): Time in frames.
  - `time` (number): Time in seconds (instead of frame).
  - `value` (number): The key's value.
- **`operandi.key.addMany`** — Adds many keys on many channels of one item as one undo step; a key at a frame that has one replaces its value.
  - `item` (item reference): Item id (default the active item).
  - `keys` (object, required): Channel name to a list of [frame, value], e.g. {"pos.Y": [[0, 0], [12, 1]]}.
  - `slope` (string): Both sides of each new key: auto, smoothFlat, autoFlat, flat, linear, stepped or manual.
- **`operandi.key.keepShape`** — Keys channels at a time without changing their curves (GE-32 Key Keeping Shape).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `frame` (number): Time in frames.
  - `time` (number): Time in seconds (instead of frame).
- **`operandi.curve.behavior`** — Sets curves' behaviour before the first key and/or after the last (GE-61).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `pre` (string): constant, constantSmooth, linear, repeat, oscillate, oscillateSmooth, offsetRepeat, offsetRepeatSmooth or reset.
  - `post` (string): As pre.
- **`operandi.curve.interpolation`** — Sets curves' interpolation: every key's slopes (GE-60).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `type` (string, required): curve, linear or stepped.
- **`operandi.curve.cycle`** — Turns the cycle option on or off: the last key matches the first (GE-62).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `on` (boolean): On (default true).
- **`operandi.curve.shadow`** — Copy to Shadow, Replace with Shadow, Swap or Clear Shadow (GE-80).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `action` (string): copy (default), replace, swap or clear.
- **`operandi.curve.eulerFilter`** — Unwraps rotation curves that jump by whole turns (GE-X1).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
- **`operandi.curve.simplify`** — Removes keys that change the curve by no more than a tolerance (GE-X2).
  - `channels` (string): Channels as item:name,...; default the selected channels, else the selected keys' channels.
  - `tolerance` (number): Largest change allowed (default 0.001).
- **`operandi.time.set`** — Sets the current time (TK-01); not an undo step (TK-05). Snaps to a frame with Time Snap on.
  - `frame` (number): Time in frames.
  - `time` (number): Time in seconds (instead of frame).
- **`operandi.time.step`** — Steps the current time by frames (TK-63; Shift+Left/Right, comma/period).
  - `frames` (number): Frames to step (default 1; negative steps back).
- **`operandi.time.go`** — Goes to the current range's first or last frame, or the previous, next, first or last key of the selected items or channels (TK-63).
  - `to` (string): first, last, prevKey, nextKey, firstKey or lastKey (default first).
- **`operandi.time.play`** — Plays or stops playback through the current range (TK-60; /).
  - `backwards` (boolean): Play backwards (default false).
  - `stop` (boolean): true stops, false starts; default toggles.
- **`operandi.time.keyTime`** — Sets the key time alone, where new keys land (TL-20), or resets it to follow the current time.
  - `frame` (number): Time in frames.
  - `time` (number): Time in seconds (instead of frame).
  - `reset` (boolean): Follow the current time again.
- **`operandi.channel.applyPreset`** — Apply Properties preset values to explicit item or shader layer channels.
  - `preset` (object, required): Preset name and channels as [target, value] pairs. Targets use item:name or layer:id:name.
- **`operandi.channel.copy`** — Copies channel values for Paste.
  - `channels` (string): item:name,... (default the selected channels).
- **`operandi.channel.paste`** — Pastes copied channel values: by name, else in order; one undo step.
  - `channels` (string): item:name,... (default the selected channels, else the selected items).
- **`operandi.channel.select`** — Selects a channel for keying (UIC-119), or clears the channel selection.
  - `channel` (string): item:name, or none.
  - `channels` (string): item:name,... all selected, none toggled (a Shift-click range or label sweep, #133).
  - `add` (boolean): Toggle channel: in the selection, or add channels: to it (default false: replace).
- **`operandi.key.select`** — Selects keys in the track row (TL-41).
  - `keys` (string): Comma-separated keys as item:name@frame or item:name@123t for exact ticks.
  - `mode` (string): replace, add, remove, all or clear (default replace).
- **`operandi.marker.select`** — Selects markers (TL-52).
  - `ids` (string): Marker ids, comma separated.
  - `add` (boolean): Add to the selection (default false).
- **`operandi.key.copy`** — Copies the selected keys (or the selected items' keys at the key time) to the key clipboard (TL-45/47); not an undo step. No arguments.
- **`operandi.key.set`** — Sets keys at the key time with the channels' current values (TK-20/21; S keys the selected channels).
  - `channels` (string): Channels as item:name,... (pos.X, rot.Y, scl.Z or an item.channel name); default the selected channels.
- **`operandi.key.toggle`** — A status-light click: keys the channels, or removes their keys at the key time when every one has one (TK-20).
  - `channels` (string): Channels as item:name,... (pos.X, rot.Y, scl.Z or an item.channel name); default the selected channels.
- **`operandi.key.remove`** — Removes the channels' keys at the key time or the given time (TK-24 Remove Key).
  - `channels` (string): Channels as item:name,... (pos.X, rot.Y, scl.Z or an item.channel name); default the selected channels.
  - `frame` (number): Time in frames.
  - `time` (number): Time in seconds (instead of frame).
- **`operandi.key.transforms`** — Keys position, rotation, scale or all three of the selected items (TK-22; Shift+W/E/R/Y).
  - `type` (string): position, rotation, scale or all (default all).
- **`operandi.key.items`** — Keys every animated channel of the selected items (TK-23; Shift+S). No arguments.
- **`operandi.key.removeAnimation`** — Removes every key of the channels, keeping their current values (TK-24).
  - `channels` (string): Channels as item:name,... (pos.X, rot.Y, scl.Z or an item.channel name); default the selected channels.
- **`operandi.key.reset`** — Removes every key of the channels and puts back their default values (TK-24).
  - `channels` (string): Channels as item:name,... (pos.X, rot.Y, scl.Z or an item.channel name); default the selected channels.
- **`operandi.key.bake`** — Keys the channels on every frame of the current range (TK-24).
  - `channels` (string): Channels as item:name,... (pos.X, rot.Y, scl.Z or an item.channel name); default the selected channels.
- **`operandi.key.apply`** — Keys every edited-but-not-keyed channel at the key time (TK-41 Apply). No arguments.
- **`operandi.key.discard`** — Drops every edited-but-not-keyed value back to its curve (TK-41 Discard). No arguments.
- **`operandi.key.autoKey`** — Sets Auto Key: off, animated or all (TK-30).
  - `mode` (string, required): off, animated or all.
- **`operandi.key.move`** — Moves the selected keys by frames (TL-42, Shift...).
  - `frames` (number, required): Frames to move (negative moves earlier).
- **`operandi.key.scale`** — Scales the selected keys' timing around a pivot (TL-43, Scale...).
  - `factor` (number, required): Timing factor, above 0.
  - `frame` (number): Pivot frame (default the key time).
  - `time` (number): Time in seconds (instead of frame).
- **`operandi.key.invert`** — Reverses the selected keys' timing within their span (TL-45 Invert...). No arguments.
- **`operandi.key.delete`** — Deletes the selected keys (TL-45 Delete / Delete Related).
  - `related` (boolean): Also the sibling X/Y/Z keys at the same times.
- **`operandi.key.slope`** — Sets the selected keys' slope type (TL-45/46).
  - `type` (string, required): auto, smoothFlat, autoFlat, flat, linear, linearIn, linearOut, stepped or manual.
  - `side` (string): in, out or both (default both; linearIn/Out pick theirs).
- **`operandi.key.cut`** — Copies the selected keys to the key clipboard, then deletes them (TL-45). No arguments.
- **`operandi.key.paste`** — Pastes the key clipboard at the key time (TL-45): merge, insert (later keys move along) or replace (keys in the pasted span go).
  - `mode` (string): merge, insert or replace (default merge).
- **`operandi.time.insertFrame`** — Moves the selected items' keys after the key time one frame later (TL-21). No arguments.
- **`operandi.time.removeFrame`** — Moves the selected items' keys after the key time one frame earlier, never deleting keys (TL-21). No arguments.
- **`operandi.time.settings`** — Sets the scene's time settings (TK-03/04): frame rate, scene and current range (frames), time display, Auto Key, Time Snap, Play Real Time, End Behavior, Auto Update Existing Keys.
  - `fps` (number): Frames per second.
  - `start` (number): Scene range start, frames.
  - `end` (number): Scene range end, frames.
  - `rangeStart` (number): Current range start, frames.
  - `rangeEnd` (number): Current range end, frames.
  - `display` (string): frames, seconds, smpte or film.
  - `autoKey` (string): off, animated or all.
  - `snap` (boolean): Time Snap.
  - `realTime` (boolean): Play Real Time.
  - `endBehavior` (string): hold, repeat or wrap.
  - `autoUpdate` (boolean): Auto Update Existing Keys.
- **`operandi.time.range`** — Sets the current range in frames (TL-13), or resets it to the scene range.
  - `start` (number): Start frame.
  - `end` (number): End frame.
  - `reset` (boolean): Back to the scene range.
- **`operandi.time.fit`** — Fits the current range to the selected items' or channels' keys, or every key (TL-14; A / Shift+A).
  - `all` (boolean): Every key in the scene.
- **`operandi.marker.add`** — Adds a time marker at the current or given time, owned by the selected item or the scene (TL-50/51; M).
  - `frame` (number): Time in frames.
  - `time` (number): Time in seconds (instead of frame).
  - `scene` (boolean): Owned by the scene even with items selected.
- **`operandi.marker.edit`** — Changes markers (TL-52/53): time, shift, length, end, label, shape, colour, Show Label, Frame Limits, Snap to Frames.
  - `ids` (string): Marker ids; default the selected markers.
  - `frame` (number): New start frame.
  - `shift` (number): Frames to move by.
  - `length` (number): Range length, frames (0: a plain marker).
  - `endFrame` (number): Range end frame.
  - `label` (string): Label.
  - `shape` (string): triangle, square, diamond or bar.
  - `color` (string): r,g,b 0-1.
  - `showLabel` (boolean): Show the label above the marker.
  - `frameLimits` (boolean): Limit playback and stepping to the range.
  - `snapToFrames` (boolean): Move start and end onto whole frames.
- **`operandi.marker.delete`** — Deletes markers (TL-52).
  - `ids` (string): Marker ids; default the selected markers.
- **`transform.channel`** — Set one transform channel of an item (default the active item); value "?" answers the current value. One undo step; on the Texture Locator a live Move/Rotate/Scale/Transform holds, one step inside that tool, as a drag of its handle (PD-Q12).
  - `name` (string, required): pos.X/Y/Z (metres), rot.X/Y/Z (radians, or with deg), scl.X/Y/Z (a Texture Locator's Size, at least 0.001) or shearXY/XZ/YZ (the lean: XY is how far the item's Y axis leans toward X per unit of Y; 0 is none).
  - `value` (any, required): The new value; "?" reads it.
  - `mode` (integer): Not supported yet (the map's mode); leave it out.
  - `item` (integer): Item id; default the active item.
  - `filter` (string): Not supported yet (the map's filter); leave it out.
  - `replace` (string): Not supported yet (the map's replace); leave it out.
- **`transform.reset`** — Reset part of every selected item's transform to identity (position 0, rotation 0, scale 100%, shear 0). Children follow; geometry is untouched; locked items are skipped. One undo step, none when nothing changes.
  - `type` (string): translation, rotation, scale, shear or all; default all.
- **`transform.freeze`** — Bake part of every selected mesh item's transform into its points, then set that part to identity, so nothing moves on screen. Children are compensated; mirrored scale reverses polygons; locked items and non-mesh items are skipped. One undo step, none when nothing changes.
  - `type` (string): translation, rotation, scale, shear or all; default all.
- **`item.setType`** — Change a light's type, keeping what both types share (Light Properties > Type), or a mesh item's type (Items list > Change Type).
  - `type` (string, required): Light type: Directional, Point, Spot, Area, Cylinder, Photometric, Mesh, Dome or Portal. On a mesh item: staticMesh (triangles that can be placed but not edited) or mesh (editable again).
  - `mask` (string): Not supported yet (the map's mask); leave it out.
  - `item` (integer): Item id; default the active item.
- **`light.temperature`** — Set a light's colour from a colour temperature (Light Material > Set Temperature).
  - `kelvins` (number, required): Colour temperature, kelvins.
  - `gamma` (number): Not supported yet (the map's gamma); leave it out.
  - `item` (integer): Item id; default the active item.
- **`light.mesh`** — Set a Mesh Light's Prototype mesh (or none).
  - `light` (integer): The Mesh Light's item id; default the active item.
  - `mesh` (string, required): The mesh item id, or "none". A Mesh Light that renders replaces this mesh in the render, so hiding the light from the camera hides the mesh too: give it a copy to keep the part.
- **`light.photometryFile`** — Load an IES photometry file into a Photometric light (Light Properties > Photometry File > Browse...). Sets the light's file, Radiant Intensity, Width and Height in one undo step; a file that can't be read changes nothing.
  - `filename` (string, required): The IES file's path. A relative path counts from the working folder.
  - `item` (integer): Item id; default the active item.
- **`texture.setIMap`** — Set an Image Map layer's Image: a scene image by name or file path, or none.
  - `image` (string, required): Scene image name or file path, or "none".
  - `name` (string): Not supported yet (the map's name); leave it out.
  - `layer` (integer, required): The Image Map layer's id.
- **`operandi.material.rename`** — Rename a material tag on polygons, masks, stored settings and its Material layer in one undo step.
  - `old` (string, required): The material's current name.
  - `new` (string, required): The new name.
- **`operandi.shader.addGroup`** — Add a Material Group masking a polygon tag to the Shader Tree.
  - `tag` (string, required): The polygon tag the group masks.
  - `type` (string): Material (default), Part or Selection Set.
  - `layer` (integer): The selected layer it is placed relative to.
- **`operandi.shader.create`** — Add a kit's material (a renderer-owned material) to the Shader Tree.
  - `type` (string, required): The kit material type, <kit id>.<name>.
  - `layer` (integer): The selected layer it is placed relative to.
  - `x` (number): Its place on the Material Group's board.
  - `y` (number): Its place on the Material Group's board.
- **`texture.delete`** — Delete a texture layer (Shader Tree or environment) and its unshared Texture Locator.
  - `item` (integer, required): The texture layer's id.
- **`texture.setLocator`** — Set a texture layer's Texture Locator item (or none).
  - `locator` (string, required): Locator item id, or "none".
  - `layer` (integer, required): The texture layer's id.
- **`texture.setVMap`** — Set a Vertex Map texture layer's map by name (or none).
  - `name` (string, required): Vertex map name, or "none".
  - `layer` (integer, required): The Vertex Map layer's id.
- **`mask.setPTag`** — Set a Group's Polygon Tag: a tag name, "(all)" or "(none)".
  - `name` (string, required): Tag name, (all) or (none).
  - `layer` (integer, required): The Group layer's id.
- **`mask.setPTagType`** — Set a Group's Polygon Tag Type (Material, Part or Selection Set); the tag goes back to (none).
  - `name` (string, required): Tag type.
  - `layer` (integer, required): The Group layer's id.
- **`item.channel`** — Set one channel of an item (default the active item) or of a shader layer; value "?" answers the current value. Channel names are Operandi's own for now (docs/COMMAND_REGISTRY.md lists them).
  - `name` (string, required): Channel name, e.g. intensity, color (color.r for one part), opacity.
  - `value` (any, required): The value: number, true/false, text, r,g,b, an item id or none; "?" reads it. Percents 0–1, distances metres, angles radians.
  - `mode` (integer): Not supported yet (the map's mode); leave it out.
  - `item` (item reference): Item id (default the active item) or mesh operation op:<item>:<op>.
  - `layer` (integer): A shader-tree layer id instead of an item (Operandi's own argument).
  - `scene` (boolean): true: the scene's own time channels fps, start, end, time (seconds) instead of an item (Operandi's own argument).
- **`environment.light`** — Set Physical Sun: the directional light whose direction places the sun of a Physically-based Daylight environment (environments-2026-11-09 §3). One undo step.
  - `envMaterial` (integer): The Environment Material's layer id; default the active environment's.
  - `sunLight` (any, required): A directional light's item id, or none.
- **`smoothing.set`** — Set the smooth-shading rule (one for every mesh: the default material's smoothing). Fields not given keep their value. Viewport, exports and renders all use it; a material's own smoothing and smoothing_angle are kept but not used yet.
  - `amount` (number): How far corners bend toward the averaged normal: 0 flat, 1 fully smooth (the default); -1..2 allowed.
  - `angle` (number): Smoothing angle, radians: neighbouring polygons within this angle blend (default 40° = 0.698).
  - `crease_by_angle` (boolean): Off blends every connected polygon (creases only from groups); default true.
  - `crease_by_hard_edges` (boolean): Smoothing breaks at hard edges (hardedge.set); default true.
  - `groups` (string): Smoothing groups: "off", "crease" (default) or "force".
- **`operandi.shader.tree`** — Read the Shader Tree as JSON: layers [{layer, parent, depth, name, type, enable, library, tag_type and tag (Material Groups), kit (a kit's material kind)}], top row first. The ids work with layer: arguments (operandi.shader.create, operandi.shader.addGroup, item.channel, mask.setPTag). No arguments.
- **`image.list`** — List the scene's images as JSON: images [{id, name, path, width, height, sequence}], in the Images list's order; sequence is true for numbered files that play. The commands that take an image take any of its name, path and id. No arguments.
- **`Center`** — Center selection mode. No arguments.
- **`Pivot`** — Pivot selection mode. No arguments.
- **`operandi.center.toBounds`** — Move centers to a point on each mesh's world bounding box.
  - `side` (string): center (default), top, bottom, left, right, front, or back
- **`operandi.pivot.toBounds`** — Move pivots to a point on each mesh's world bounding box.
  - `side` (string): center (default), top, bottom, left, right, front, or back
- **`operandi.center.toPivot`** — Move the center onto the pivot. No arguments.
- **`operandi.transform.setPosition`** — Set the selected item, center or pivot position.
  - `mode` (string): local (default) or world
  - `x` (number): X value (default 0)
  - `y` (number): Y value (default 0)
  - `z` (number): Z value (default 0)
- **`operandi.transform.setRotation`** — Set the selected item, center or pivot rotation (radians).
  - `mode` (string): local (default) or world
  - `x` (number): X value (default 0)
  - `y` (number): Y value (default 0)
  - `z` (number): Z value (default 0)
- **`operandi.transform.addEntry`** — Add a transform entry of kind position, rotation or scale at row (0 = top, default), starting at no move, no turn or 100%. One undo step.
  - `kind` (string, required): position, rotation or scale.
  - `row` (integer): Where it goes, counted from the top; default 0.
  - `name` (string): The entry's name; default `<Kind> (<item>)`.
  - `item` (integer): Item id; default the active item.
- **`operandi.transform.deleteEntry`** — Delete an added transform entry. The item's own Position, Rotation and Scale can't be deleted. One undo step.
  - `entry` (integer, required): The entry's id, as `operandi.transform.addEntry` made it. Rows can move; the id stays.
  - `item` (integer): Item id; default the active item.
- **`operandi.transform.moveEntry`** — Move the row at from to row to (0 = top). Nothing compensates: the item's placement changes with the order. One undo step.
  - `from` (integer, required): The row to move, counted from the top.
  - `to` (integer, required): Where it goes.
  - `item` (integer): Item id; default the active item.
- **`operandi.transform.resetEntry`** — Reset an added transform entry to its default value. The item's own entries reset with transform.reset. One undo step.
  - `entry` (integer, required): The entry's id, as `operandi.transform.addEntry` made it. Rows can move; the id stays.
  - `item` (integer): Item id; default the active item.
- **`operandi.transform.renameEntry`** — Rename an added transform entry. One undo step.
  - `entry` (integer, required): The entry's id, as `operandi.transform.addEntry` made it. Rows can move; the id stays.
  - `name` (string, required): The new name.
  - `item` (integer): Item id; default the active item.
- **`operandi.transform.setEntry`** — Set an added entry's value as [x, y, z]: metres for position, radians for rotation, factors for scale. One undo step.
  - `entry` (integer, required): The entry's id, as `operandi.transform.addEntry` made it. Rows can move; the id stays.
  - `value` (array, required): [x, y, z].
  - `item` (integer): Item id; default the active item.
- **`operandi.transform.zero`** — Move part of every selected item's transform into a new entry of its transform stack, named Position Zero, Rotation Zero or Scale Zero, and set the item's own value to 0 (100% for scale), so nothing moves on screen. Locked items are skipped. One undo step, none when nothing changes.
  - `type` (string): translation, rotation, scale or all; default all.
- **`operandi.workPlane.addBookmark`** — Give the selected polygons a work plane bookmark, or every polygon of the active mesh when none is selected. A bookmark is only a name on polygons: it holds no position.
  - `name` (string, required): The bookmark's name.
- **`operandi.workPlane.useBookmark`** — Select the polygons carrying a work plane bookmark and align the work plane to them where they are now. Switches to Polygons mode.
  - `name` (string, required): The bookmark's name.
  - `plane` (integer): The plane to take when the polygons face every way, as a closed mesh's do: 0 XZ (default), 1 YZ, 2 XY.
- **`operandi.workPlane.renameBookmark`** — Rename a work plane bookmark on the selected polygons that carry it, or on all of them when none is selected.
  - `name` (string, required): The bookmark's name.
  - `to` (string, required): The new name.
- **`operandi.workPlane.removeBookmark`** — Remove a work plane bookmark from the whole active mesh, whatever is selected.
  - `name` (string, required): The bookmark's name.
- **`operandi.workPlane.matchPosition`** — Move to the Work Plane origin. No arguments.
- **`operandi.workPlane.matchRotation`** — Turn to the Work Plane axes. No arguments.
- **`operandi.workPlane.matchItemPosition`** — Move the selected items to the Work Plane origin. No arguments.
- **`operandi.workPlane.matchItemRotation`** — Turn the selected items to the Work Plane axes. No arguments.
- **`operandi.workPlane.matchCenterPosition`** — Move the selected items' centers to the Work Plane origin. No arguments.
- **`operandi.workPlane.matchCenterRotation`** — Turn the selected items' centers to the Work Plane axes. No arguments.
- **`operandi.workPlane.matchPivotPosition`** — Move the selected items' pivots to the Work Plane origin. No arguments.
- **`operandi.workPlane.matchPivotRotation`** — Turn the selected items' pivots to the Work Plane axes. No arguments.
- **`operandi.nodeMaterial.import`** — Import a node graph file (JSON) as Node Material layers, placed as Add Layer places one; all or nothing per material. One undo step.
  - `filename` (string, required): The node graph file.
  - `layer` (integer): A shader-tree layer the new layers go next to; default as Add Layer with nothing selected.
- **`operandi.nodeMaterial.makeUnique`** — Give a Node Material layer its own copy of the graph it shares with other layers, one undo step. Refused when no other layer uses the graph.
  - `layer` (integer, required): The Node Material layer's id (shader_tree_get lists layers).
- **`operandi.nodeMaterial.setDefault`** — Set a node graph's shared exposed default (layers without their own value follow), one undo step; value "?" answers the current default.
  - `graph` (integer, required): The graph's id (shader_tree_get lists node graphs).
  - `input` (string, required): The exposed input's name, e.g. Tint.
  - `value` (any, required): A number, r,g,b text or [r, g, b] (0..1 components); "?" reads it.
- **`operandi.nodes.add`** — Add a free MaterialX node (noise3d, multiply... with its output type) to a Material Group's node view.
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): The MaterialX category, e.g. noise3d.
  - `type` (string): Its output type, e.g. color3 (the default) or float.
  - `x` (number): Canvas x.
  - `y` (number): Canvas y.
- **`operandi.nodes.addToPage`** — Put boxes taken off a Material Group's board back on its page.
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): Box names or node graph keys (free:Noise), comma-separated.
- **`operandi.nodes.connect`** — Wire a free node into <node>.<input> or layer:<id>.<channel>, or one part of it (.r, .u, .x...); the input's own value is kept but stops applying.
  - `group` (integer, required): The Material Group's layer id.
  - `from` (string, required): The free node.
  - `output` (string): Its output (out), or one part of it (out.x).
  - `to` (string, required): <node>.<input> or layer:<id>.<channel>, with a part after a dot if one (layer:4.diffuse_color.g).
- **`operandi.nodes.delete`** — Delete free nodes or layer boxes (layer:<id>) from a Material Group's node view; mixing nodes are refused.
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): Box names, comma-separated.
- **`operandi.nodes.disconnect`** — Remove the wires into one or more inputs.
  - `group` (integer, required): The Material Group's layer id.
  - `to` (string, required): <node>.<input> or layer:<id>.<channel>, comma-separated for several.
- **`operandi.nodes.hide`** — Hide boxes in a Material Group's node view; renders don't change.
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): Box names, comma-separated.
- **`operandi.nodes.move`** — Place a box in a Material Group's node view.
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): The box.
  - `x` (number, required): Canvas x.
  - `y` (number, required): Canvas y.
- **`operandi.nodes.removeFromPage`** — Take boxes off a Material Group's board page; renders don't change.
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): Box names or node graph keys (free:Noise), comma-separated.
- **`operandi.nodes.setOperation`** — Set a Math node's Operation (add, subtract, multiply, divide, min, max or power).
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): The Math node.
  - `op` (string, required): add, subtract, multiply, divide, min, max or power.
- **`operandi.nodes.setSplit`** — Show a board port split into its parts (r g b, u v, x y z) or whole.
  - `group` (integer, required): The Material Group's layer id.
  - `port` (string, required): <node>.<port>, e.g. Mix.fg, Noise.out or layer:4.diffuse_color.
  - `split` (boolean, required): true to split it, false to show it whole.
- **`operandi.nodes.setValue`** — Set a free node's input value (a number, or comma-separated numbers).
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): The free node.
  - `input` (string, required): Its input.
  - `value` (any, required): A number or comma-separated numbers.
- **`operandi.nodes.show`** — Show hidden boxes in a Material Group's node view.
  - `group` (integer, required): The Material Group's layer id.
  - `node` (string, required): Box names, comma-separated.
- **`operandi.nodes.showAll`** — Show every hidden box in a Material Group's node view.
  - `group` (integer, required): The Material Group's layer id.
- **`operandi.kit.driverStack`** — Replace the ordered driver setup on an item in one undo step. Driver output channels belong to the item.
  - `item` (integer, required): The destination item id.
  - `stack` (array, required): Ordered driver records with kind, version, settings, inputs and outputs.
- **`operandi.kit.driverWire`** — Connect two typed Schematic ports in one undo step. Rejects cycles and links from a shadowed output.
  - `source` (integer, required): Source item id.
  - `sourceSlot` (integer, required): Source driver position in its stack.
  - `output` (integer, required): Source output port.
  - `target` (integer, required): Target item id.
  - `targetSlot` (integer, required): Target driver position in its stack.
  - `input` (integer, required): Target input port.
- **`operandi.kit.check`** — Port report of a reference-style kit (folder or .zip with an index.cfg), read without running anything: parts with status works/partly/not yet/never, count, files and step, and the commands it uses, known and unknown. Text by default; format json for {kit, name, version, platform_ok, parts, notes, commands}.
  - `path` (string, required): The kit folder or .zip.
  - `format` (string): "text" (default) or "json".
- **`operandi.kit.panelGet`** — Read a kit panel's values (docs/KITS.md, [[panel]]): with key, that value as JSON; without, every value and the status.
  - `panel` (string, required): The panel, <kit id>.<panel id>.
  - `key` (string): One value's key, or status.
- **`operandi.statistics.count`** — Count a Statistics panel row (e.g. polygons.vertices:3) on the active meshes: "n (m selected)".
  - `row` (string, required): A Statistics row, e.g. polygons.vertices:3, edges.border:flat, polygons.part:Wheel.
- **`operandi.statistics.select`** — Add (default), remove or select only a Statistics panel row's elements, one undo step.
  - `row` (string, required): A Statistics row, e.g. polygons.vertices:3, edges.border:flat, polygons.part:Wheel.
  - `action` (string): "add" (default), "remove" or "only".
- **`operandi.statistics.hide`** — Hide (default) or unhide a Statistics panel row's elements, one undo step.
  - `row` (string, required): A Statistics row, e.g. polygons.vertices:3, edges.border:flat, polygons.part:Wheel.
  - `action` (string): "hide" (default) or "unhide".
- **`operandi.statistics.rename`** — Rename a named Statistics panel row everywhere, one undo step.
  - `row` (string, required): A Statistics row, e.g. polygons.vertices:3, edges.border:flat, polygons.part:Wheel.
  - `name` (string, required): The new name.
- **`operandi.statistics.delete`** — Delete a named Statistics panel row's tag, set or map (elements stay), one undo step.
  - `row` (string, required): A Statistics row, e.g. polygons.vertices:3, edges.border:flat, polygons.part:Wheel.
- **`operandi.statistics.move`** — Move a vertex map row to place index: (0 = first) among its kind's maps, one undo step.
  - `row` (string, required): A Statistics row, e.g. polygons.vertices:3, edges.border:flat, polygons.part:Wheel.
  - `index` (integer, required): The vertex map's new place among its kind's maps, 0 = first.
- **`operandi.statistics.paste`** — Paste row from: onto row: (sets add members, maps overwrite values), one undo step.
  - `row` (string, required): A Statistics row, e.g. polygons.vertices:3, edges.border:flat, polygons.part:Wheel.
  - `from` (string, required): The copied row.
- **`operandi.statistics.clear`** — Remove a vertex map's values from the current mode's selection, or every value when nothing is selected. Cleared points and corners have no value (not 0) and the map stays. One undo step.
  - `row` (string, required): A Statistics row, e.g. polygons.vertices:3, edges.border:flat, polygons.part:Wheel.
- **`operandi.stitch.shape`** — Adds the shape as a hidden mesh under the Stitch Generator and lays copies of it; the mesh can be edited like any other.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
  - `shape` (string, required): thread, twisted or flat.
- **`stitchPtGen.addBBall`** — Turns Baseball on; refused with Double, Cross or V.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.addCross`** — Turns Cross on; refused with V or Baseball.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.addDouble`** — Turns Double on; refused with Baseball.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.addEyes`** — Adds a Stitch Holes texture layer above the Base Material; its Opacity, Effect and Hole Size are the layer's. Refused when the stitches have holes already.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.addNew`** — Makes a Stitch Generator with an Instancer under it, selected, in one undo step. What isn't given comes from the selection: in Edge mode the selected edges on the active mesh, otherwise a mesh of curves, then the alignment mesh, then the stitch mesh in the order picked. With no stitch mesh, a built-in shape is added. Says what is missing.
  - `along` (string): curves; edges (the selected edges, followed live); unlinked (one smooth curve made from them); or new (an empty mesh, selected, to draw curves in).
  - `source` (integer): The mesh with the curves.
  - `surface` (integer): The alignment mesh the stitches rest on.
  - `stitch` (integer): The stitch mesh.
  - `shape` (string): A built-in stitch instead: thread, twisted or flat.
  - `name` (string): The new item's name (default the alignment mesh's name with _StitchItem).
- **`stitchPtGen.addV`** — Turns V on; refused with Cross or Baseball.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.freeze`** — One new mesh with every stitch where it shows, its materials kept; the Stitch Generator and its Instancer are hidden, not removed. One undo step.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
  - `name` (string): The mesh's name (default Stitches_ and the alignment mesh's name).
- **`stitchPtGen.remBBall`** — The stitches go back to one straight line.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.remCross`** — The stitches turn back to straight.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.remDouble`** — The stitches go back onto the curve.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.remEyes`** — Removes the stitches' Stitch Holes layers.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`stitchPtGen.remV`** — The stitches turn back to straight.
  - `item` (integer): The Stitch Generator's item id, or its Instancer's (default the active item).
- **`select.editSet`** — Store the current selection as a named selection set.
  - `name` (string, required): Set name.
- **`select.useSet`** — Select a named selection set.
  - `name` (string, required): Set name.
  - `mode` (string): "replace" (default), "add" or "remove".
- **`select.deleteSet`** — Delete a selection set.
  - `name` (string): Set name; omit to delete every set of the current mode.
  - `all` (boolean): true deletes every set of the current mode.
- **`selset.ungroup`** — Delete a selection-set group (the sets stay).
  - `name` (string, required): Group name.
- **`select.convertGroup`** — Group selection sets.
  - `name` (string, required): Group name.
  - `sets` (array of strings): Set names; default every set of the current mode.
- **`vertMap.new`** — Add a weight map to the active meshes and select it (the one the Vertex Map Tools and the Vertex Map falloff use), or with type uv a UV map to the active mesh that becomes its selected UV map; one undo step.
  - `name` (string, required): The new map's name.
  - `type` (string): "weight" (the default), "uv" (also "txuv"), "morf" (a relative morph, starts empty) or "spot" (an absolute morph, starts at the points' own positions, or empty with init false; MRF-11). A new morph becomes the picked morph. "rgb" or "rgba" makes a colour map, which becomes the picked colour map (CLR-01).
  - `init` (boolean): Give points a starting value: value for a weight map (0 when left out), color for a colour map (light grey when left out), their own position for an absolute morph. It goes on the current mode's selected points, or the points of its selected edges or polygons, and the others get no value; a selection on one active mesh limits them all. With nothing selected, and in Items and Materials mode, every point gets it, but in the component modes not a point only hidden or locked polygons use. false leaves the map empty. A relative morph always starts empty. Default: an absolute morph gets its values; other maps only when value or color is given.
  - `color` (string): For type rgb or rgba: the colour the points start with (see init), "r g b" or "r g b a" (rgba, alpha 1 when left out), linear, e.g. "0.2 0.4 0.6". Ignored for other types.
  - `value` (number): The weight the points start with (see init), e.g. 0.5.
- **`select.vertexMap`** — Select the weight map the Vertex Map Tools and the Vertex Map falloff use (one at a time).
  - `name` (string): The map's name; left out selects none.
  - `type` (string): "weight" (default) or "wght"; "morf" or "spot" picks morph maps: set picks only this one, add adds it after the picked ones (edits go to the first), remove takes it out; no name picks none (MRF-13). "rgb" or "rgba" picks the colour map that colour edits write and the Vertex Map style shows, one at a time (CLR-10).
  - `mode` (string): "set" (default) or "add" select it; "remove" selects none.
- **`operandi.vertexMap.query`** — Read the vertex maps edits go to as JSON: weight (a name or null), morphs and colors (lists, the first picked is the one edits write), item (the mesh read) and uv (that mesh's current UV map, or null). Weight, morph and colour maps are picked by name for every mesh, so a mesh may not have them.
  - `item` (integer): The mesh whose UV map to read; the active one when left out.
- **`operandi.colorMap.clamp`** — Lower every component of the picked colour map that is above cutoff to cutoff. With nothing selected it acts on every point and on every corner that has a colour of its own; selected polygons limit it to their points and their own corners; selected points or edges to the points alone. One undo step.
  - `cutoff` (number, required): The highest component left (1 = full).
- **`operandi.colorMap.jitter`** — Add to each component of the picked colour map its own random offset, anywhere from -amount to amount. With nothing selected it acts on every point and on every corner that has a colour of its own; selected polygons limit it to their points and their own corners; selected points or edges to the points alone. Points with no colour stay empty. One undo step.
  - `amount` (number, required): The largest offset (0.1 = 10 %).
  - `seed` (number): A whole number; the same seed gives the same offsets. Left out, every run is different.
- **`operandi.colorMap.quantize`** — Round every component of the picked colour map to the nearest multiple of amount, halves up. With nothing selected it acts on every point and on every corner that has a colour of its own; selected polygons limit it to their points and their own corners; selected points or edges to the points alone. One undo step.
  - `amount` (number, required): The step between components, above 0.
- **`operandi.colorMap.setValue`** — Set one component of the picked colour map (select.vertexMap type:rgb) on the active meshes: the selected points, or the selected edges' or polygons' points, or every point when nothing is selected. The other components become 0 where a point had no value; corners of those points with a colour of their own get the component too. One undo step.
  - `component` (number, required): 0 (R), 1 (G), 2 (B) or 3 (A, RGBA maps only).
  - `value` (number, required): The component's new value, 1 = full.
- **`operandi.colorMap.smooth`** — Blend each point's colour in the picked RGB map with the points it shares an edge with, count times. Selected points only, or every point when nothing is selected. A point's corner colours are averaged in and replaced by the result; points with no colour get one. RGBA maps are refused. One undo step.
  - `amount` (number): How strongly the neighbours count (1 = 100 %, default 0).
  - `count` (number): How many passes (default 3).
- **`operandi.colorMap.unify`** — Remove each corner colour of the picked colour map whose components are all within cutoff of its point's colour, so the point's colour shows there. Selected polygons only, or every polygon when nothing is selected; refused with points or edges selected. A point with no colour keeps its corners. One undo step.
  - `cutoff` (number): The largest difference removed (default 1).
- **`operandi.morph.apply`** — Add amount times morph source to every active mesh that has it: into the picked morph where the mesh has one, else into the base points. The source map is unchanged; one undo step.
  - `source` (string, required): The morph map to apply.
  - `amount` (number, required): 1 = 100 %; may be negative or past 1.
- **`morph.push`** — Add distance times each point's base normal to the picked morph, on every active mesh that has it. Selected points, or the points of selected edges or polygons, only; every point when nothing is selected. The base mesh stays. One undo step.
  - `distance` (number): Meters outward (default 0); negative pushes inward.
  - `absolute` (boolean): Replace the stored move instead of adding to it (default false).
  - `pushExisting` (boolean): Push along the move a point already has, where it has one (default false).
  - `angleCorrection` (boolean): Push a point farther where polygons meet at an angle: 1.73 times at a box corner (default false).
- **`operandi.morph.mirror`** — Write each point's morph value, reflected across the symmetry plane, to its mirror partner on every active mesh with morph source. Selected points are the sources; with none selected the + side wins. Needs Symmetry on. One undo step.
  - `source` (string, required): The morph map to mirror.
  - `dest` (string): The map to write into: the source (default), another morph of the same kind, or a new name.
- **`operandi.morph.setValue`** — Set one component of the picked morph on the selected points of the active meshes. Relative: the other components become 0 where a point had no value; absolute: the other two are kept. One undo step.
  - `axis` (number, required): 0 (X), 1 (Y) or 2 (Z).
  - `value` (number, required): The component's new value.
- **`operandi.weightMap.clamp`** — Lower every value of the selected weight map that is above cutoff to cutoff. Lower values, negatives included, are left. Selected points only, or every point when nothing is selected; points with no value stay empty. One undo step.
  - `cutoff` (number, required): The highest value left (1 = 100 %).
- **`operandi.weightMap.cull`** — Remove every value of the selected weight map that is below cutoff, so those points have none. hollow keeps the ones joined by an edge to a kept value, as a one-point ring. Selected points only, or every point when nothing is selected. One undo step.
  - `cutoff` (number, required): The lowest value kept (1 = 100 %).
  - `hollow` (boolean): Keep a one-point ring of low values round the kept ones (default false).
- **`operandi.weightMap.falloff`** — Write weight map name on the active meshes, making it when it is new: 1 at the selected points, falling evenly to 0 at radius from the nearest of them. connectivity measures along the mesh's edges, so only joined points are reached, and stores 0 on the first points past radius; off, distance is straight. The map keeps no other values. With nothing selected every point gets 1. Selects the map. One undo step.
  - `name` (string): The weight map written (default "Weight").
  - `radius` (number): Where the weight reaches 0, in metres (default 0.1).
  - `connectivity` (boolean): Measure along edges (default true) or straight.
- **`operandi.weightMap.jitter`** — Add to each value of the selected weight map its own random offset, anywhere from -amount to amount. Selected points only, or every point when nothing is selected; points with no value stay empty. One undo step.
  - `amount` (number, required): The largest offset (0.1 = 10 %).
  - `seed` (number): A whole number; the same seed gives the same offsets. Left out, every run is different.
- **`operandi.weightMap.math`** — Combine aScale x (A + aOffset) and bScale x (B + bOffset) by operation, and blend the result into weight map destination by amount, wherever A or B has a value; a source with no value on a point counts as 0 there. A point where divide would divide by zero keeps its value. Selected points only, or every point when nothing is selected; other values stay. The destination must exist. One undo step.
  - `destination` (string, required): The weight map written.
  - `operation` (string): "add" (default), "multiply", "average", "subtract" (A - B) or "divide" (A / B); all but add need bMap.
  - `amount` (number): How much of the result replaces the old value, 1 = 100 % (default 1).
  - `aMap` (string, required): The first source map.
  - `aType` (string): "weight" (default) or "morf" (a relative morph).
  - `aMode` (string): How a morph gives one number: "direct" (X, the default), "component", "magnitude", "maximum" or "minimum".
  - `aIndex` (number): The component for "component": 0 (X, the default), 1 (Y) or 2 (Z).
  - `aScale` (number): 1 = 100 % (default 1).
  - `aOffset` (number): Added to the value before the scale (default 0).
  - `bMap` (string): The second source map; left out, only the first is used.
  - `bType` (string): "weight" (default) or "morf" (a relative morph).
  - `bMode` (string): How a morph gives one number: "direct" (X, the default), "component", "magnitude", "maximum" or "minimum".
  - `bIndex` (number): The component for "component": 0 (X, the default), 1 (Y) or 2 (Z).
  - `bScale` (number): 1 = 100 % (default 1).
  - `bOffset` (number): Added to the value before the scale (default 0).
- **`operandi.weightMap.mirror`** — Copy the values of weight map source across the symmetry plane on every active mesh that has it. Into the same map the + side wins where both sides have a value; into another map the whole source is reflected and stays as it is. With points selected only their mirror partners are written. Other values of the destination are kept. Needs Symmetry on. One undo step.
  - `source` (string, required): The weight map to mirror.
  - `dest` (string): The weight map to write into: the source (default), another one, or a new name.
- **`operandi.weightMap.normalize`** — Remap the selected weight map's values in proportion so the lowest becomes min and the highest max. With points selected, only they are measured and changed. When all the values are equal they become max. One undo step.
  - `min` (number): The new lowest value (default -1 = -100 %).
  - `max` (number): The new highest value (default 1 = 100 %).
- **`operandi.weightMap.quantize`** — Round every value of the selected weight map to the nearest multiple of amount. Selected points only, or every point when nothing is selected; points with no value stay empty. One undo step.
  - `amount` (number, required): The step size, above 0 (0.25 = 25 %).
- **`operandi.weightMap.setVertex`** — Set point number point of the active mesh to value in weight map name. A map or point the mesh doesn't have is left alone, without an error. One undo step.
  - `name` (string, required): The weight map.
  - `point` (number, required): The point's number, from 0.
  - `value` (number, required): The new value (1 = 100 %).
- **`operandi.weightMap.smooth`** — Blend each point's value in the selected weight map with the points it shares an edge with, count times. Selected points only, or every point when nothing is selected; a point with no value counts as 0 and gets one. Amount 0 changes nothing. One undo step.
  - `amount` (number): How strongly the neighbours pull, 1 = 100 % (default 0).
  - `count` (number): How many passes (default 3).
- **`scene.saveAs`** — Export the scene to an interchange file, as File > Export does (Mesh Stack results, hidden items as hidden). The document keeps its own file name and unsaved state, and nothing is added to the history. Here it only exports: it needs filename plus a format (format:, or a file extension that names one); to save the .opscene use scene_save.
  - `filename` (string, required): The file to write.
  - `format` (string): obj, stl, stlAscii, gltf, glb, geo, svg, lxo, ply, plyAscii, abc, usd, usda, usdc, usdz, fbx, 3mf, step, iges, lwo or lws; default from the file's extension (.stl and .ply mean binary, .stp and .igs are STEP and IGES). USD needs the running app's exporter (operandi-mcp --attach).
  - `export` (boolean): Accepted; here scene.saveAs always exports.
  - `animation` (string): USD: on (default; time samples once a frame over the scene range), off, or current (the current frame only).
  - `items` (string): Export only these item ids (comma-separated), in this order; a group brings everything inside it. An item whose parent is left out keeps its world place.
  - `local` (boolean): With items: write each item in its own coordinates (no parent, no placement). Default false.
  - `selected` (boolean): true: only the selected items, everything under them and the items above them (which keep them in place); the rest is left out as if deleted. Default false, the whole scene.
  - `smooth` (boolean): true writes smoothed (subdivision) meshes as their smooth shape at the render level, false as their rough unsmoothed cage, in the formats that hold plain polygons (OBJ, STL, PLY, glTF, FBX, Alembic, 3MF, GEO, SVG). Default: smooth for STL and 3MF, the cage for the others unless the File I/O preference Smooth Shape is on. LXO, LWO, LWS and USD keep the smoothing itself; STEP and IGES are always smooth.
- **`operandi.mdd.attach`** — Attach standard MDD in pivot-relative or absolute LWO coordinates, or explicitly attach a Layout MDDE world cache. The cache rest points must match the editable mesh in order.
  - `filename` (string): The existing MDD cache. Omit in the app to choose a file.
  - `item` (integer): The mesh item. Defaults to the active item.
  - `offset` (number): Delay playback by this many seconds. Defaults to zero.
  - `space` (string): local (default), layout-object for absolute LWO coordinates, or layout-world for the Layout 2025.0.5 MD Multi-Baker Y-up MDDE variant.
  - `pivot` ([x, y, z]): Source LWO layer pivot in XYZ file metres for layout-object or layout-world. Defaults to zero.
- **`operandi.mdd.relink`** — Relink the first Mesh Stack row to a byte-identical MDD cache. Use replace:true to bind a different cache that matches the original rest points in order.
  - `filename` (string): The existing MDD cache. Omit in the app to choose a file.
  - `item` (integer): The mesh item. Defaults to the active item.
  - `replace` (boolean): Allow a new cache revision. Defaults to false.
- **`operandi.mdd.export`** — Bake the specified mesh at each scene frame. The destination must be a new MDD filename.
  - `filename` (string): The new MDD cache. Omit in the app to choose a file.
  - `item` (integer): The mesh item. Defaults to the active item.
  - `first` (signed integer): First frame, inclusive. Defaults to the frame containing the scene start.
  - `last` (signed integer): Last frame, inclusive. Defaults to the frame containing the scene end.
  - `space` (string): local (default) or layout-object for absolute LWO coordinates.
  - `pivot` ([x, y, z]): Source LWO layer pivot in XYZ file metres for layout-object. Defaults to zero.
- **`operandi.scene.import`** — Add the meshes of an interchange file (OBJ, STL, glTF/GLB, GEO, PLY, FBX, Alembic, 3MF, USD ...) to the open scene as one undo step "Import <file>", with the same reader as File > Import. The added items keep the file's hierarchy and become the item selection. A missing, unreadable or unsupported file is an error and nothing changes; .opscene files open with scene.open and .lxo needs File > Open.
  - `filename` (string, required): The file to import.
- **`reference.add`** — Add a Reference item linking a file (USD, an Operandi scene, or any file Import reads): its items show and render under it, read-only, and the scene saves only the path. It goes at the top of the scene, or under parent; the new item becomes the selection. One undo step.
  - `filename` (string, required): The file to link.
  - `parent` (integer): The item to put it under; omit for the top of the scene.
- **`reference.makeLocal`** — Make Local: a Reference item's linked items become ordinary items under it (item, else the selected Reference item); it stays as a Group Locator. One undo step.
  - `item` (integer): The Reference item; omit for the selected one.
- **`reference.reload`** — Read linked files again to show changes made on disk: one Reference item's (item), one file (filename), else the selected Reference items', else every one's. Not an undo step; scene_info's references say which files changed on disk.
  - `item` (integer): A Reference item whose file to read again.
  - `filename` (string): A linked file to read again.
- **`layer.mergeMeshes`** — Merge the selected meshes (two or more; select.item mode:add picks more) into one, as Merge Meshes does; one undo step. No arguments.
- **`hide.sel`** — Hide the selected elements of the active mesh (everything when nothing is selected), one undo step; hidden polygons drop out of the UV tools. No arguments.
- **`hide.unsel`** — Hide the elements of the active mesh that aren't selected, one undo step. No arguments.
- **`hide.invert`** — Swap which elements of the active mesh are hidden, one undo step. No arguments.
- **`unhide`** — Show every hidden element of the selected meshes (every mesh in Item mode or when no mesh is selected), one undo step. No arguments.
- **`operandi.selection.query`** — Read the selection as JSON: mode (vertex, edge, polygon, item, center, pivot), tag_mode (material, part, selection_set, or null), item (the active one), items (every selected one, active first), vertices, edges ([a, b]) and faces of the active mesh in pick order, meshes [{item, vertices, edges, faces}] for every active mesh, and on_stack {level, vertices, edges, faces} or null: components picked on the active mesh's Mesh Stack result, whose numbers are that result's (level: top, base, or an operation's id). Each mode keeps its own list, also while another mode is on. With item, the lists are that mesh's and meshes is left out.
  - `item` (integer): Read this mesh's own vertices, edges and polygons.
- **`select.element`** — Select one component by number. The mesh must be a selected item. A mesh or number that doesn't exist changes nothing and is no error. The component mode stays as it is.
  - `layer` (number, required): The mesh's number, from 1 in the order the meshes were made.
  - `type` (string, required): vertex, polygon or edge (or 0, 1, 2).
  - `mode` (string, required): set, add, remove or toggle (or 0-3); set clears the others of the same type.
  - `index` (number, required): The element's number, from 0; for an edge its first point, or alone the edge's own number.
  - `index2` (number): An edge's second point.
  - `index3` (integer): Accepted, not used yet: a polygon, for one side of a UV seam.
- **`operandi.select.elements`** — Select many components of one kind by number, as one step. The mesh must be a selected item. Numbers that don't exist are left out. The component mode stays as it is.
  - `layer` (number, required): The mesh's number, from 1 in the order the meshes were made.
  - `type` (string, required): vertex, polygon or edge (or 0, 1, 2).
  - `mode` (string, required): set, add, remove or toggle (or 0-3); set clears the others of the same type.
  - `numbers` (string): The elements' numbers, from 0, with ranges: 0-5 8 12.
- **`operandi.select.booleanSeam`** — Select, on every selected mesh, the edges its latest Boolean, Solid Drill or Axis Drill made where the surfaces cross. Switches to Edges mode. One undo step. Refused when no selected mesh has such edges.
  - `mode` (string): set (default) replaces the edge selection; add or remove changes it.
- **`operandi.falloff.setCurve`** — Choose Shape Curve and replace its keys in one undo step.
  - `keys` (array, required): Ordered [position, weight] pairs from position 0 to 1.
  - `layer` (integer): Layer index. 0 is the first layer and the default.
  - `falloff` (integer): Mesh Stack falloff item ID. Omit for a tool falloff.
- **`operandi.falloff.getCurve`** — Read the Curve's keys as ordered [position, weight] pairs.
  - `layer` (integer): Layer index. 0 is the first layer and the default.
  - `falloff` (integer): Mesh Stack falloff item ID. Omit for a tool falloff.
- **`operandi.workPlane.query`** — Read the work plane as JSON: automatic (each view picks its own; center, axes and normal are then null), center [x, y, z] in world metres, axes (X and Z in the plane, Y its normal) and normal. No arguments.
- **`operandi.render.addPerLightOutputs`** — Add one Light Path Expressions Render Output per renderable light, skipping lights that already have one. No arguments.
- **`operandi.render.addOutput`** — Add a Render Output of type effect (its Shader Tree name, e.g. Depth or Shading Normal) on top of the Shader Tree.
  - `effect` (string, required): The output's type, as the Shader Tree names it.
- **`operandi.render.renderer`** — Set the scene's renderer to name (cycles, or a kit renderer's full id <kit>.<name>); name ? reads it.
  - `name` (string, required): The renderer id, or ? to read it.
- **`operandi.render.renderers`** — List the renderers as JSON: id, label, kit, available, missing, outputs. No arguments.
- **`operandi.render.rendererSetting`** — Set one of the scene's kit renderer's own settings: key is the setting's key, value its new value (true/false, a number or text, as the setting takes). Without value, list the settings as JSON or read key's value.
  - `key` (string): The setting's key (from the list).
  - `value` (string): The new value; leave out to read.
  - `renderer` (string): The kit renderer's id (default the scene's own), so a kit can set its settings while another renderer is chosen.
- **`operandi.render.rendererChoices`** — Give one of a kit renderer's settings new choices: a JSON list of values, or of {value, label} objects, which holds the setting's default. The setting must say choices_change. Changes nothing in the scene.
  - `key` (string, required): The setting's key.
  - `choices` (string, required): The choices, a JSON list.
  - `renderer` (string): The kit renderer's id (default the scene's own).
- **`operandi.render.snapshot`** — Write the render snapshot (scene.json, scene.bin, materials/) for the current frame or frame into the folder path, without rendering. Needs a render camera.
  - `path` (string, required): The folder to write (made if needed).
  - `frame` (number): The frame (default the current one).
- **`operandi.passGroup.create`** — Create a render pass group, one undo step; it becomes the group the pass table shows.
  - `name` (string): Its name (default Passes).
  - `channels` (string): item:name, layer:id:name or scene:name, comma separated (default the channel selection).
  - `items` (string): Item ids or names for the group's Items (default none).
- **`operandi.passGroup.delete`** — Delete a pass group, one undo step; the scene gets the base values back.
  - `group` (string): Group id or name (default the current group).
- **`operandi.passGroup.rename`** — Rename a pass group, one undo step.
  - `group` (string): Group id or name (default the current group).
  - `name` (string, required): New name.
- **`operandi.passGroup.current`** — Pick the group the pass table shows; view state, not an undo step.
  - `group` (string): Group id or name, or none.
- **`operandi.passGroup.addChannels`** — Add channels to a pass group, one undo step; ones already in it stay.
  - `group` (string): Group id or name (default the current group).
  - `channels` (string): item:name, layer:id:name or scene:name (default the channel selection).
- **`operandi.passGroup.removeChannels`** — Remove channels from a pass group (all:true empties it), one undo step; their overrides are dropped and the base comes back.
  - `group` (string): Group id or name (default the current group).
  - `channels` (string): The channels (default the channel selection).
  - `all` (boolean): Remove every channel.
- **`operandi.passGroup.addItems`** — Add items to a pass group's item list, one undo step; ones already in it stay. channels: names channels of each item to add as well.
  - `group` (string): Group id or name (default the current group).
  - `items` (string): Item ids or names, comma separated (default the selected items).
  - `channels` (string): Channel names to add for each item too, e.g. visible,pos.X (default none).
- **`operandi.passGroup.removeItems`** — Remove items from a pass group's item list (all:true empties it), one undo step. channels:true also removes the group's channels of those items, as removeChannels does.
  - `group` (string): Group id or name (default the current group).
  - `items` (string): Item ids or names (default the selected items).
  - `channels` (boolean): Also remove the group's channels of these items.
  - `all` (boolean): Remove every item.
- **`operandi.pass.create`** — Create a pass that stores nothing yet (it shows the base), one undo step.
  - `group` (string): Group id or name (default the current group).
  - `name` (string): Its name (default Pass).
  - `activate` (boolean): Activate it too.
- **`operandi.pass.duplicate`** — Duplicate a pass after itself, one undo step.
  - `pass` (string, required): Pass id, or name with group.
  - `group` (string): Group for a pass name.
- **`operandi.pass.delete`** — Delete a pass, one undo step.
  - `pass` (string, required): Pass id, or name with group.
  - `group` (string): Group for a pass name.
- **`operandi.pass.rename`** — Rename a pass, one undo step; names are unique in their group.
  - `pass` (string, required): Pass id, or name with group.
  - `group` (string): Group for a pass name.
  - `name` (string, required): New name.
- **`operandi.pass.uniqueNames`** — Rename passes that share a name, one undo step.
  - `group` (string): Group id or name (default the current group).
- **`operandi.pass.move`** — Move a pass to to: (0 is first) or by: places, one undo step.
  - `pass` (string, required): Pass id, or name with group.
  - `group` (string): Group for a pass name.
  - `to` (integer): New place, 0 = first.
  - `by` (integer): Places to move, negative = earlier.
- **`operandi.pass.sort`** — Sort the passes A to Z, one undo step.
  - `group` (string): Group id or name (default the current group).
- **`operandi.pass.activate`** — Activate a pass: its values go into the scene and edits to the group's channels go into it; one undo step.
  - `pass` (string): Pass id, name with group, or none.
  - `group` (string): Group (for a name, or none).
- **`operandi.pass.setRender`** — Set whether batch renders include a pass (no value toggles), one undo step.
  - `pass` (string, required): Pass id, or name with group.
  - `group` (string): Group for a pass name.
  - `value` (boolean): On or off.
- **`operandi.pass.setValue`** — Set what a pass stores for one of its group's channels, one undo step; an active pass's value reaches the scene, an inactive one's is only stored.
  - `pass` (string, required): Pass id, or name with group.
  - `group` (string): Group for a pass name.
  - `channel` (string, required): item:name, layer:id:name or scene:name.
  - `value` (string, required): The value, as item.channel takes it.
- **`operandi.pass.clearValue`** — Drop what a pass stores for a channel, one undo step.
  - `pass` (string, required): Pass id, or name with group.
  - `group` (string): Group for a pass name.
  - `channel` (string, required): item:name, layer:id:name or scene:name.
- **`operandi.pass.render`** — Render passes one after another with Cycles, each to <name>_<pass>.<format>; the passes active before come back at the end. The app runs it; cancel:true stops after the current picture.
  - `group` (string): Group id or name (default the current group).
  - `passes` (string): Pass ids or names (default every pass whose Render is on).
  - `all` (boolean): Every pass of the group.
  - `combinations` (boolean): Render the ticked combinations instead.
  - `folder` (string): Folder (default the project's renders folder).
  - `name` (string): File name before the pass (default Render).
  - `format` (string): png or exr (default png).
  - `samples` (integer): Samples per pixel.
  - `width` (integer): Picture width (with height).
  - `height` (integer): Picture height (with width).
  - `camera` (integer): Camera item id.
  - `frames` (boolean): Render every pass over the current frame range, <name>_<pass>_<frame>.<format> (default false: one picture at the current time).
  - `start` (number): First frame (renders frames; default the current range's).
  - `end` (number): Last frame (renders frames; default the current range's).
  - `cancel` (boolean): Stop the running batch.
- **`operandi.passCombo.categories`** — Set the combination categories, in order, one undo step.
  - `groups` (string): Group ids or names, comma separated, or all.
- **`operandi.passCombo.add`** — Add one combination to the list, one undo step; one already in it isn't added twice.
  - `passes` (string, required): Pass ids or names, comma separated, one per group.
- **`operandi.passCombo.addCross`** — Add the cross product of the category groups' passes to the list, one undo step. No arguments.
- **`operandi.passCombo.remove`** — Remove combinations, one undo step.
  - `index` (integer): Its place in the list, from 0.
  - `all` (boolean): Remove every combination.
- **`operandi.passCombo.setRender`** — Set whether a batch render includes a combination (no value toggles; all:true sets every one), one undo step.
  - `index` (integer): Its place in the list, from 0.
  - `all` (boolean): Every combination.
  - `value` (boolean): On or off.
- **`operandi.passCombo.toGroup`** — Make one pass per ticked combination in a pass group (made when missing, kept out of the categories); each holds what its chosen passes hold, else the base. Passes of the same name are replaced. One undo step.
  - `name` (string): The group (default Combinations).
  - `all` (boolean): Every combination, ticked or not.
- **`operandi.pass.record`** — Start or stop recording channels into a pass group: while on, every item or layer channel an undo step changes becomes a member (with a pass active, its old value stays the base and the new one goes into the pass). Session state, not saved, not an undo step.
  - `group` (string): Group id or name (default the current group).
  - `enable` (boolean): On or off (default toggles).
- **`operandi.pass.fromItems`** — Make one pass per item, named after it, in which that item shows and the other given items are hidden; existing passes of the group hide them too, and a pass with an item's name is reused. One undo step.
  - `group` (string): Group name or id (default the current group; a new name makes one).
  - `items` (string): Item ids, comma separated (default the selected items).
  - `shown` (string): The pass's own item: default or on.
  - `hidden` (string): The other items: allOff (with children) or off.
- **`operandi.pass.snapshot`** — Make a pass holding the current values of the selected channels and the selected items' transforms (or channels:), in a group (default Snapshots, made when missing). One undo step.
  - `group` (string): Group name (default Snapshots).
  - `name` (string): Pass name (default Snapshot).
  - `channels` (string): The channels (default the channel and item selection).
- **`operandi.passGroup.exportCsv`** — Write the group's stored values as CSV; an empty cell means the pass inherits the base.
  - `group` (string): Group id or name (default the current group).
  - `path` (string, required): The .csv file.
  - `semicolon` (boolean): Separate fields with ; and write numbers with a decimal comma, for a spreadsheet set to German or another comma-decimal language.
- **`operandi.passGroup.importCsv`** — Read a CSV written by Export CSV (or a spreadsheet) back into the group, one undo step; dryRun:true only reports what would change, create:true makes missing passes. Commas or semicolons (with decimal commas) both work; a channel whose item id is not in this scene is found by the item's name.
  - `group` (string): Group id or name (default the current group).
  - `path` (string, required): The .csv file.
  - `create` (boolean): Make passes the file names but the group lacks.
  - `dryRun` (boolean): Only report the changes.
- **`operandi.bake.item.add`** — Add a bake item, one undo step. Its lists start empty: every mesh with the UV map is a target and every enabled render output is baked (none of them with tangentNormal:true).
  - `kind` (string): outputs (default: render outputs into pictures) or textures (into the images of Image Map textures; it has no uvMap, outputs, size, file or UDIM settings).
  - `name` (string): Its name (default Bake Item).
  - `uvMap` (string): The UV map baked into.
  - `cage` (string): A morph map of the targets that says how far to look for sources, instead of distance.
  - `distance` (number): How far to look for sources on both sides, in metres (default 0).
  - `fromSource` (boolean): Bake the sources' look instead of the targets' own (default false).
  - `hiddenTargets` (boolean): Bake hidden targets too (default false).
  - `hiddenSources` (boolean): Bake from hidden sources too (default false).
  - `hiddenOutputs` (boolean): Bake listed render outputs that are switched off too (default false).
  - `tangentNormal` (boolean): Bake a tangent space normal map too, green up (default false). With an empty outputs list it is the only picture.
  - `save` (boolean): Write files (default false: the pictures only go to the Render window).
  - `width` (integer): Picture width, 1-16384 (default 1024).
  - `height` (integer): Picture height, 1-16384 (default 1024).
  - `pattern` (string): File name without its extension; <output>, <FFFF> (frame), <pass>, <mesh> (baked into), <map> (UV map), <file> (the scene's name) and [parts left out when they don't apply].
  - `folder` (string): The folder files go to.
  - `format` (string): PNG (8-bit), PNG (16-bit), JPEG, TIFF (8-bit), TIFF (16-bit), OpenEXR (float), OpenEXR Multilayer, Radiance HDR, Targa or BMP (default PNG (8-bit)).
  - `udim` (boolean): One set of pictures per UDIM tile (default false).
  - `udimStart` (integer): First UDIM tile (default 1001).
  - `udimEnd` (integer): Last UDIM tile (default 1001).
- **`operandi.bake.item.delete`** — Delete bake items, one undo step.
  - `items` (string, required): Bake item ids or names, comma separated.
- **`operandi.bake.item.duplicate`** — Duplicate bake items with all their settings and lists, one undo step. Each copy comes right after its bake item.
  - `items` (string, required): Bake item ids or names, comma separated.
- **`operandi.bake.item.set`** — Change the given settings of a bake item, one undo step; the others stay.
  - `item` (string): Bake item id or name (default the only one).
  - `name` (string): Its name (default Bake Item).
  - `uvMap` (string): The UV map baked into.
  - `cage` (string): A morph map of the targets that says how far to look for sources, instead of distance.
  - `distance` (number): How far to look for sources on both sides, in metres (default 0).
  - `fromSource` (boolean): Bake the sources' look instead of the targets' own (default false).
  - `hiddenTargets` (boolean): Bake hidden targets too (default false).
  - `hiddenSources` (boolean): Bake from hidden sources too (default false).
  - `hiddenOutputs` (boolean): Bake listed render outputs that are switched off too (default false).
  - `tangentNormal` (boolean): Bake a tangent space normal map too, green up (default false). With an empty outputs list it is the only picture.
  - `save` (boolean): Write files (default false: the pictures only go to the Render window).
  - `width` (integer): Picture width, 1-16384 (default 1024).
  - `height` (integer): Picture height, 1-16384 (default 1024).
  - `pattern` (string): File name without its extension; <output>, <FFFF> (frame), <pass>, <mesh> (baked into), <map> (UV map), <file> (the scene's name) and [parts left out when they don't apply].
  - `folder` (string): The folder files go to.
  - `format` (string): PNG (8-bit), PNG (16-bit), JPEG, TIFF (8-bit), TIFF (16-bit), OpenEXR (float), OpenEXR Multilayer, Radiance HDR, Targa or BMP (default PNG (8-bit)).
  - `udim` (boolean): One set of pictures per UDIM tile (default false).
  - `udimStart` (integer): First UDIM tile (default 1001).
  - `udimEnd` (integer): Last UDIM tile (default 1001).
- **`operandi.bake.item.link`** — Change one of a bake item's lists, one undo step.
  - `item` (string): Bake item id or name (default the only one).
  - `list` (string, required): targets (meshes baked into), sources (meshes whose look is baked), outputs, or for a texture bake item textures (Image Map layers with the Effect Normal, Object Normal or Displacement).
  - `mode` (string): add (default), set or remove.
  - `from` (string): Which meshes: selected (default), active or inactive.
  - `ids` (string): These meshes, render outputs or textures instead, ids or names, comma separated.
- **`operandi.bake.item.query`** — Read every bake item as JSON: id, name, kind, settings, targets, sources, outputs, textures, and problems (stops: the bake wouldn't start). No arguments.
- **`operandi.bake.item.bake`** — Bake with Cycles, one bake item after another. The app runs it; an item with a problem that stops it is skipped and reported. cancel:true stops.
  - `items` (string): Bake item ids or names, comma separated, baked in this order (default all).
  - `index` (integer): The bake item at this place instead, counted from 0.
  - `createFolder` (boolean): Make the folders the items save in when they aren't there (default false: such an item is skipped).
  - `cancel` (boolean): Stop the running bake.
- **`operandi.shot.add`** — Add a shot below the selected row, one undo step; it becomes the selected row. Takes the same fields as operandi.shot.set.
  - `code` (string): Its code (default the next free SH010, SH020 ...).
  - `name` (string): Its name.
  - `frames` (string): First-last frame (1-120), or one frame for a still.
  - `camera` (string): Camera id or name.
  - `note` (string): Note.
  - `status` (string): Status text.
- **`operandi.shot.delete`** — Delete a shot, one undo step; an entered shot is left first.
  - `shot` (string): Shot id or code (default the selected row).
- **`operandi.shot.duplicate`** — Copy a shot below itself with a free code, one undo step.
  - `shot` (string): Shot id or code (default the selected row).
- **`operandi.shot.move`** — Move a shot to row index (from 0), one undo step.
  - `shot` (string): Shot id or code (default the selected row).
  - `index` (integer, required): The row it moves to, from 0.
- **`operandi.shot.set`** — Change shot fields, one undo step. group: with passes: picks passes in that pass group (several, split by |, render once per combination; empty picks none). actor: with action: picks the action that actor plays, and shows the actor as a column.
  - `shot` (string): Shot id or code (default the selected row).
  - `code` (string): New code.
  - `name` (string): Name.
  - `frames` (string): First-last frame, one frame, or empty to keep the scene's range.
  - `camera` (string): Camera id or name (empty: the scene's render camera).
  - `note` (string): Note.
  - `status` (string): Status text.
  - `render` (boolean): Ticked for Render Marked.
  - `group` (string): A pass group (id or name).
  - `passes` (string): Its passes, split by | (Oak|Walnut).
  - `actor` (string): An actor (id or name).
  - `action` (string): The action it plays in the shot (id or name; none: the animation outside every action; empty: no pick).
  - `column` (string): A free column (for name templates).
  - `value` (string): The free column's value (empty removes it).
- **`operandi.shot.current`** — Pick the row the panel selects; not an undo step.
  - `shot` (string): Shot id or code, or none.
- **`operandi.shot.enter`** — Activate the pass the shot picks in each shown group and the action it picks for each shown actor, make its camera the render camera and its frames the scene range, one undo step. The shot only picks: nothing else changes.
  - `shot` (string): Shot id or code (default the selected row).
- **`operandi.shot.leave`** — Put back the frame range, render camera and actions the scene had before the shot, one undo step; passes stay as they are. No arguments.
- **`operandi.shot.skip`** — Skip one combination of the groups a shot picks several passes in, one undo step.
  - `shot` (string): Shot id or code (default the selected row).
  - `combo` (string, required): One pass per such group, in column order, split by |.
  - `skip` (boolean): false takes it back in (default true).
- **`operandi.shot.template`** — Set the template ({code}, {name}, {status}, {passes}, a pass group's or an actor's name, or a free CSV column), one undo step.
  - `template` (string): The template; empty uses {code}_{passes}.
- **`operandi.shot.showGroup`** — Add a pass group column (each shot picks its passes there), one undo step.
  - `group` (string, required): Pass group id or name.
  - `index` (integer): Column place, from 0 (default the end).
- **`operandi.shot.hideGroup`** — Remove the column (the pass group stays), one undo step.
  - `group` (string, required): Pass group id or name.
- **`operandi.shot.showActor`** — Add an actor's column (each shot picks the action it plays there), one undo step.
  - `actor` (string, required): Actor id or name.
  - `index` (integer): Column place among the actors, from 0 (default the end).
- **`operandi.shot.hideActor`** — Remove the column (the actor and the shots' picks stay, but hidden picks don't count), one undo step.
  - `actor` (string, required): Actor id or name.
- **`operandi.shot.render`** — Render shots one after another with Cycles, each frame of each shot to <name>_<frame>.<format>; the scene comes back as it was. The app runs it; cancel:true stops after the current picture.
  - `shots` (string): Shot ids or codes, split by | (default every ticked shot).
  - `marked` (boolean): Only ticked shots (default true without shots).
  - `folder` (string): Folder (default the project's renders folder).
  - `format` (string): png or exr (default png).
  - `samples` (integer): Samples per pixel.
  - `width` (integer): Picture width (with height).
  - `height` (integer): Picture height (with width).
  - `cancel` (boolean): Stop the running batch.
- **`operandi.shot.exportCsv`** — Write one row per shot: code, name, frames, camera, status, note, render, one column per shown pass group (several passes split by |), one per shown actor (action:Name) and the free columns.
  - `path` (string, required): The .csv file.
  - `semicolon` (boolean): Separate fields with ; for a spreadsheet set to German.
- **`operandi.shot.importCsv`** — Read a CSV into the shot list, one undo step; new codes make shots, create:true makes missing passes and group:Name columns; dryRun:true only reports.
  - `path` (string): The .csv file.
  - `text` (string): The CSV text instead of a file.
  - `create` (boolean): Make missing passes and pass groups.
  - `dryRun` (boolean): Only report what would change.
<!-- /command-args -->

### Commands made headless on 2026-11-11 (branch mcp-gaps)

- `poly.freeze`: bare uses the last successful Freeze's options (core
  `Editor::freeze_preset`), never the dialog.
- `scale.absolute`: values not given take the window's defaults (the
  window's own fields stay the app's); `mode:grab` is answered as a query
  (`{"value": "Grab Size: x × y × z m"}`) and changes nothing.
- `vertMap.new`, `select.vertexMap`.
- `operandi.nodeMaterial.import`; `operandi.nodeMaterial.setDefault`, with
  `value:"?"` answered like `item.channel`.
- `scene.saveAs` with a filename plus a format (`format:`, or an
  extension that names one) writes obj/stl/gltf/glb/geo/svg/lxo/ply/abc
  and USD files as File > Export does, from the scene as Mesh Stacks evaluate
  it. It never changes the document's path or saved state and adds no
  history step. Without a filename, or for a plain `.opscene`, it refuses
  (use `scene_save`). USD needs the exporter the app registers: it works
  through `--attach`; the headless sidecar says so instead.
- `tool_run` takes `falloffs`: a Vertex Map (mode, index, mix) and Invert
  stack the tool runs under for that call only (the falloff from before
  comes back afterwards). The Add Falloff menu's `falloff.vertexMap` and
  `falloff.invert` are tool-starting entries in the registry, so they stay
  out of `command_run`.
- Not headless: `sculpt.liveWeightEdit`. Its setting belongs to the app's
  sculpt session (it only changes what a brush stroke updates), so a
  command run on the editor has nothing to change.

### Bridge tools waiting for registry commands

These bridge tools still do their own work because the command registry
has no command for it yet (plan L6 / UIC-160: the bridge should run
registry commands). They move onto the registry when these are added:

- `scene_import`: `scene.importReference` (filename, meshes, shaders,
  lights, environments, cameras) is in the name map
  (`specifications/command-names/MODO-NAMES-SUBSET.txt`) but not in the
  registry. Until then it reads the file with File > Import's reader and adds
  it through the Assembly preset load.
- `view_set viewport`: no registry command makes a viewport the active one.
  (`view_set shading` already runs the registry's `view3d.shadingStyle`.)
- `panel_show`: no registry command shows a panel or brings its tab to the
  front. The Window menu has no panel entries; the tab strip and its "+" menu
  change the panel groups directly.

### Atomic calls

Each call runs on a clone of the editor and is published only if every
command in it succeeds. A failed `tool_run` never leaves a tool armed, and a
failed `select` never leaves a half-made selection. Failures come back as
tool results with `isError: true` and the editor's own message (for example
"Extend supports open boundary edges"), not as protocol errors, so the agent
can read and react to them.

## What the first slice covers

Tested end to end through the message layer (`crates/operandi-mcp/tests`):
handshake and errors; cube → select → extrude → bevel with exact counts;
undo/redo restoring identical meshes; failed calls leaving state unchanged;
grow, convert, triple, rename, item transform, world-space readback; save and
reload.

Smoke-run on a cube (not yet in tests): sphere, cylinder, Transform, Move,
Rotate, Scale, Smooth Shift, Thicken, edge extrude/slide/crease/bevel/chamfer,
vertex bevel/extrude/merge/slide. Extend, Edge Relax and Tear correctly refuse
a closed cube; they need suitable fixtures.

Not exposed yet: Pen, Ellipsoid and Cone sessions (their one-shot
`primitive_add` is), Bridge, Spike, Polygon
Reduction, Chamfer Edit, Poly Haul, Sketch Extrude, Linear and Radial
falloffs (Vertex Map and Invert are `tool_run falloffs`), action center,
work plane, bevel presets, LXO import (`scene_import` refuses `.lxo`:
its import asks which groups to bring in), and multi-step interactive staging
(`Apply`/`Continue` within one tool session). Each is a few lines in
`bridge.rs` when a recipe needs it.

## Next

1. ~~**Attach to the running app.**~~ Done: see "Inside the running app".
2. **Interactive staging.** `tool_activate` / `tool_set` / `tool_apply` /
   `tool_drop` / `tool_cancel` for recipes that test live-session history.
3. **Stable identities.** Expose the identity runtime (`FaceHandle` etc.) so
   recipes can name elements independently of index order after edits.
4. **Scene digests.** A canonical, rounded mesh dump and hash for cheap
   result comparison on the research side.
