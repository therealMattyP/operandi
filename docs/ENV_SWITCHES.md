# Environment switches

The `OPERANDI_*` names the app, its helpers and its build read, plus the
capture harness and a few one-off checks. Most are for developers and tests.
None is needed to use the app.

Not listed: the many knobs that only particular tests read (look in the test
itself), and the variables only shell scripts read (each script explains its
own).

Adding a switch outside a test? Add a line to the matching table. This lists
every name in the code, tests included:

```bash
git grep -hoE '"OPERANDI_[A-Z0-9_]+"' -- crates kits | sort -u
```

## Running the app

| Switch | What it does |
|---|---|
| `OPERANDI_ANIMATION` | `0` turns animation off. |
| `OPERANDI_BUNDLED_KITS` | Folder to use for the kits shipped inside the app (development runs). |
| `OPERANDI_LIBRARY_FOLDER` | Default library folder, instead of the one in the platform's data folder. |
| `OPERANDI_FFMPEG` | Path to the ffmpeg to use instead of the one on the path. |
| `OPERANDI_MCP` | `1`/`on`/`true` or `0`/`off`/`false`: whether the MCP bridge starts switched on, over the remembered choice. |
| `OPERANDI_MCP_SOCKET` | Exact address for the MCP bridge, and no other. |
| `OPERANDI_MCP_LAUNCHER_DIR` | Folder for the MCP launcher, instead of `~/.operandi/bin`. |
| `OPERANDI_HYDRA_PLUGIN_PATHS` | Hydra plug-in folders, joined like `PATH`. |
| `OPERANDI_HYDRA_LIBRARIES` | Library files the Hydra helper loads first, joined like `PATH`. |
| `OPERANDI_HYDRA_DUMP_USDA` | `1` saves the stage Storm gets as `scene.usda`, for usdview. |
| `OPERANDI_KEEP_RENDER_SNAPSHOT` | `1` keeps each kit render's snapshot and output folders. |
| `OPERANDI_CYCLES_RESOURCES` | Folder holding Cycles' kernel sources and GPU kernels. |
| `OPERANDI_PYTHON_HOME` | Where Python's standard library is, instead of the bundled copy. |
| `OPERANDI_USD_READER` | `rust` picks the pure-Rust USD reader when both are built in. |
| `OPERANDI_TIPS` | `0` keeps the Tips window away at launch (for scripts that drive the app). |
| `OPERANDI_UPDATE_FEED` | JSON file that replaces the update check's GitHub request. |

## Troubleshooting and measuring

| Switch | What it does |
|---|---|
| `OPERANDI_ALWAYS_DRAW` | `1` redraws every view on every frame. Rules out "the view shows an old picture". |
| `OPERANDI_FRAME_LATENCY` | `1` to `3`: most frames queued ahead on the graphics card. |
| `OPERANDI_GIVE_BACK` | `0` stops freed memory being handed back to Windows. |
| `OPERANDI_IDLE_PACK` | `0` stops meshes being packed while the app is idle. |
| `OPERANDI_GPU_BUDGET_MB` | Pretend graphics memory limit, for testing low-memory behaviour. |
| `OPERANDI_WIRE_INSTANCED` | Draws wireframe the older instanced way, to compare speed. |
| `OPERANDI_PEN_DEBUG` | `1` shows the pen tablet readout. |
| `OPERANDI_SPACEMOUSE_LOG` | File that gets the first raw SpaceMouse readings. |
| `OPERANDI_REPAINT_LOG` | Logs what is causing redraws. |
| `OPERANDI_TRACE_OPENS` | Prints where packed meshes get opened just to be read. |
| `OPERANDI_RENDER_CARD_PROBE` | Logs graphics memory readings while rendering. |
| `OPERANDI_B0_DEBUG` | Dumps MeshBlend strip data while it builds. |
| `OPERANDI_BENCH_ORBIT` | `scene\|frames\|report`: at launch, orbit the scene, write a report, quit. |
| `OPERANDI_BENCH_DRAG` | `scene\|frames\|report\|anywhere`: at launch, drag the largest mesh, write a report, quit. |
| `OPERANDI_TEST_PANIC` | Crashes on purpose after the first frame (`abort` for a native crash). Ignored in release builds. |

## Building

| Switch | What it does |
|---|---|
| `OPERANDI_CYCLES_LIB_DIR` | Where the built Cycles libraries are. |
| `OPERANDI_CYCLES_DEV_RESOURCES` | Cycles resource folder baked into a development build. |
| `OPERANDI_USD_LIB_DIR` | Where the built USD libraries are. |
| `OPERANDI_PYTHON_BUILD_HOME` | Python install to build against. |
| `OPERANDI_SPECS` | Where the private specs checkout is. Tests that need it run only when it exists. |
| `OPERANDI_MILESTONE1_PACKAGE` | `1` builds a packaged release. |
| `OPERANDI_DEFAULT_UPDATE_CHANNEL` | `test` makes a fresh install follow test builds. |
| `OPERANDI_GIT_COMMIT` | Stamped in by the build script: the commit. Not set by hand. |
| `OPERANDI_GIT_COMMIT_TIME` | Stamped in by the build script: the commit's time. Not set by hand. |

## Set by the app itself

The app sets these for the programs it starts. See the kit pages in the guide.

| Switch | What it carries |
|---|---|
| `OPERANDI_KIT_PROTOCOL` | Protocol version a kit helper should speak. |
| `OPERANDI_KIT_DIR` | The kit's own folder. |
| `OPERANDI_KIT_CACHE` | The kit's cache folder. |
| `OPERANDI_KIT_OPTIONS` | File with an importer's options. |
| `OPERANDI_KIT_RENDERER` | Which of a helper's renderers a render is for. |
| `OPERANDI_RENDER_FRAME` | Frame number being rendered. |
| `OPERANDI_RESTARTED_AFTER_GPU_RESET` | Marks a copy relaunched after a graphics driver reset. |

## Offscreen captures (QA builds)

Used by `tools/guide_shots.py`, `docs/guide/shots.toml` and `scripts/qa-*.py`
to take pictures without opening a window
(`crates/operandi-app/src/commands/qa.rs`). `OPERANDI_DEV_DATA` and
`OPERANDI_DEV_TITLE` also work in ordinary development builds.

| Switch | What it does |
|---|---|
| `OPERANDI_DEV_DATA` | Keep app data in this folder. |
| `OPERANDI_DEV_TITLE` | Window title. |
| `OPERANDI_QA_OFFSCREEN` | Run the capture instead of opening a window. |
| `OPERANDI_QA_CAPTURE` | Path prefix for the picture and its record. |
| `OPERANDI_QA_SIZE` | Picture size, `WIDTHxHEIGHT`. |
| `OPERANDI_QA_SCALE` | Display scale, 1 to 4. |
| `OPERANDI_QA_ZOOM` | Interface Scale, 0.5 to 2. |
| `OPERANDI_QA_FONT` | Interface font case (`missing` tries the fallback). |
| `OPERANDI_QA_VIEW` | View type, such as `Perspective` or `Front`. |
| `OPERANDI_QA_YAW`, `OPERANDI_QA_PITCH`, `OPERANDI_QA_DISTANCE` | Camera angles and distance. |
| `OPERANDI_QA_TARGET` | Orbit centre, `x,y,z`. |
| `OPERANDI_QA_QUAD` | Quad view. |
| `OPERANDI_QA_FIXED_PLANE` | Lock the work plane (plane number). |
| `OPERANDI_QA_PLANE_DISPLAY` | Work plane `On` or `Off`. |
| `OPERANDI_QA_WORKPLANE_OPACITY` | Work plane opacity, 0 to 100. |
| `OPERANDI_QA_GRID` | Grid `On` or `Off`. |
| `OPERANDI_QA_GROUND_AXES` | `Off` hides the ground axes. |
| `OPERANDI_QA_LIGHTS` | `On` shows lights. |
| `OPERANDI_QA_UV_SEAMS` | `On` shows UV seams. |
| `OPERANDI_QA_STYLE`, `OPERANDI_QA_INACTIVE_STYLE` | Display style for active and inactive meshes, by label. |
| `OPERANDI_QA_TRANSPARENCY` | `Ghost` or `XRay` on active meshes. |
| `OPERANDI_QA_BACKGROUND` | `Environment` shows the environment behind the view. |
| `OPERANDI_QA_VIEW_PROPERTIES` | Open the Viewport Properties popover. |
| `OPERANDI_QA_CATEGORY` | `Polygon` opens that toolbox tab. |
| `OPERANDI_QA_DIALOG` | Open a named dialog, such as `unsaved` or `map`. |
| `OPERANDI_QA_PREVIEW` | Open the Preview and start it. |
| `OPERANDI_QA_HOVER` | Rest the pointer on a toolbox button, by its key. |
| `OPERANDI_QA_SCROLL` | Scroll the left of the window down once. |
| `OPERANDI_QA_SELECT` | Select by number (`edges:0,3`), or as MCP-select JSON. |
| `OPERANDI_QA_KEEP_SELECTION` | Don't click to pick a polygon. |
| `OPERANDI_QA_CLEAR_SELECTION` | Start with nothing selected. |
| `OPERANDI_QA_COMMAND` | Commands to run before drawing, separated by `;`. |
| `OPERANDI_QA_LATE_COMMAND` | The same, once the window is laid out. |
| `OPERANDI_QA_TOOL` | Tool to start (`None` for none). |
| `OPERANDI_QA_TOOL_COMMAND` | Commands to run once the tool is live. |
| `OPERANDI_QA_FIELDS` | Values to type into fields. |
| `OPERANDI_QA_AFTER_COMMAND` | Commands to run after the other input. |
| `OPERANDI_QA_FINAL_COMMAND` | Commands to run after the typed fields. |
| `OPERANDI_QA_CLICKS` | World points to click, one per frame. |
| `OPERANDI_QA_STROKE` | World points for one drag. |
| `OPERANDI_QA_PRIMITIVE_DRAG` | Draw a primitive by dragging: `Ordinary` or `Ctrl`. |
| `OPERANDI_QA_PRIMITIVE_MODIFIER` | Hold `Ctrl` or `Shift` during the input. |
| `OPERANDI_QA_PRIMITIVE_HEIGHT` | Then drag the height up this many pixels. |
| `OPERANDI_QA_CUBE_STAGE` | Stage of the Cube capture (`flat` or `solid`). |
| `OPERANDI_QA_ELLIPSOID` | Ellipsoid capture profile. |
| `OPERANDI_QA_RADIAL_STATE` | `draft` captures a radial primitive unfinished. |
| `OPERANDI_QA_SOLID_SKETCH` | Solid Sketch capture mode. |
| `OPERANDI_QA_SPIKE` | Spike strength. |
| `OPERANDI_QA_CURVED_INSET` | Inset amount for the curved bevel capture. |
| `OPERANDI_QA_POLYGON_STAGE` | Stage of the polygon tool capture. |
| `OPERANDI_QA_SELECTION_FRAME` | Capture with the tool aligned to the selection. |
| `OPERANDI_QA_VERTEX` | Vertex tab action to run. |
| `OPERANDI_QA_POINTS` | Points to select for it, comma separated. |

## Tests and one-off checks

| Switch | What it does |
|---|---|
| `OPERANDI_TEST_GPU` | `off` keeps tests off the graphics card. |
| `OPERANDI_HUGE_SCALE` | Size multiplier for the huge-scene tests. |
| `OPERANDI_STREET_SCENE`, `OPERANDI_STREET_REPORT` | Scene and report path for the street orbit timing test. |
| `OPERANDI_PROBE_OUT` | Folder for physics probe points. |
| `OPERANDI_CROWN_VOXEL`, `_LAYER`, `_TENSION`, `_NO_SHEETS` | Tune the crown splash probe. |
| `OPERANDI_SYRUP_VOXEL`, `_VISCOSITY`, `_FRAMES`, `_HEIGHT`, `_NOZZLE`, `_SPEED` | Tune the syrup pour probe. |
| `OPERANDI_AVP_CAPTURE_DIR` | Save the colour space test's pictures. |
| `OPERANDI_LIGHTING_CAPTURE_DIR` | Save the lighting tests' pictures. |
| `OPERANDI_LIGHTING_BASELINE` | Run the lighting baseline capture. |
| `OPERANDI_PROGRESSIVE_DOF_CAPTURE_DIR` | Save the depth of field test's pictures. |
| `OPERANDI_TRANSPARENCY_CAPTURE_DIR` | Save the transparency test's pictures. |

## Possibly dead

Nothing in the repo's scripts, workflows or docs sets these. They belong to
checks that needed files or a setup from one particular piece of work. They
are listed, not removed: whoever owns the area should say.

| Switch | What it was for |
|---|---|
| `OPERANDI_I1_AUDIT`, `OPERANDI_I1_BINARY_SHA256` | Write an identity audit file from a running app (`commands/identity_audit.rs`). This one is in the app, not only in tests. |
| `OPERANDI_MDD_PIVOT_FIXTURE` | Pivot fixture for an ignored MDD test. |
| `OPERANDI_MDD_SCENE_CAPTURE` | Optional Windows recording compared by an MDD test. |
| `OPERANDI_LIFT_NATIVE_FIXTURE` | Native program compared against the Python Mesh Op test. |
| `OPERANDI_LWO3_SCENE`, `_OUT`, `_PROBE`, `_EDIT`, `_ROUTE`, `_CONSTANT`, `_MATERIAL_CASE` | Ignored LWO3 checks against LightWave 2025. |
| `OPERANDI_LWS_2025_RIG`, `OPERANDI_LWS_FK`, `OPERANDI_LWS_CONTROLS` | Ignored LWS rig checks against captured files. |
