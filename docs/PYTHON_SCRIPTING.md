# Python scripting

Master plan F15 / A23, kits plan K3. Operandi's own design.

## Always on

Python scripting is always on (Jason, 2026-11-30): the old Experimental >
Python scripting (preview) preference and `OPERANDI_PYTHON` are gone (an
old preferences file with the key still loads; the key is dropped on the
next save). System > **Script Console** opens the console, and System >
**Run Script…** runs a `.py` file (the panel starts in the Scripts folder, the
`Scripts` folder in Operandi's data folder).

`python` is a default feature of operandi-app, so every build includes
Python (see "Building" below). A build made with
`--no-default-features` and without it says "Python isn't in this build".

## Try these

Typed one at a time in the Script Console (it shows them when it opens);
`operandi` is already imported there. A test runs every line.

```python
operandi.run("mesh.new")
operandi.mesh_set([(-.5,-.5,-.5),(.5,-.5,-.5),(.5,.5,-.5),(-.5,.5,-.5),(-.5,-.5,.5),(.5,-.5,.5),(.5,.5,.5),(-.5,.5,.5)], [[0,3,2,1],[4,5,6,7],[0,1,5,4],[2,3,7,6],[1,2,6,5],[0,4,7,3]])
cube = operandi.mesh_get()["item"]
operandi.set_channel(cube, "pos.Y", 2)
operandi.query("transform.channel", name="pos.Y", value="?", item=cube)
operandi.set_time(0); operandi.set_key(cube, "pos.Y")
operandi.set_time(24); operandi.set_channel(cube, "pos.Y", 0); operandi.set_key(cube, "pos.Y")
operandi.set_time(12); operandi.query("operandi.anim.query", item=cube, frames="12")["channels"][0]["values"]["12"]
with operandi.undo_group("Nudge"): operandi.set_channel(cube, "pos.X", 1); operandi.set_channel(cube, "pos.Z", 1)
operandi.undo()
len(operandi.mesh_get(cube)["points"])
help(operandi)
```

## The `operandi` module

```python
import operandi

operandi.run("operandi.time.set frame:12")          # any command line
operandi.run("transform.channel", name="pos.Y", value=2, item=1)
operandi.run("no.such.thing", check=False)          # False instead of raising
q = operandi.query("operandi.anim.query", frames="0,12")  # JSON -> Python

with operandi.undo_group("Bounce"):                  # one undo step
    ...

m = operandi.mesh_get()                              # {"item", "points", "polygons"}
operandi.mesh_set([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [[0, 1, 2]])
flat = operandi.mesh_get(flat=True)["points"]        # memoryview of doubles
operandi.mesh_set(array.array("d", flat))            # points only, same count
d = operandi.mesh_get(data=True)                    # + materials, parts, kinds, uvs,
                                                     #   weights, colors, morphs, creases
operandi.mesh_set(d["points"], d["polygons"], uvs=d["uvs"])  # write back what you read
f = operandi.file_meshes("/path/model.lwo")        # a file's meshes, not imported
operandi.export_file("/path/two.obj", items=[3, 5])  # only these items
m = operandi.material_group("Red")                 # a material's layers
operandi.set_material_group("Red", {"layers": m["layers"]})  # write back

operandi.set_time(24); operandi.set_channel(1, "pos.Y", 0); operandi.set_key(1, "pos.Y")
operandi.undo(); operandi.redo()                     # CommandError when there's nothing to undo/redo
```

- `run` goes through the same path as a typed line, menus and the MCP
  bridge (UIC-160..165) and reports the command's own result: it returns
  `True` (or the answer text of a line that answers) and raises
  `operandi.CommandError` with the command's message when the command
  refuses or fails. Nothing is inferred from the undo list.
- `query` answers a query (UIC-163) and changes nothing; a line that acts
  is refused.
- A whole script is **one undo step** (UIC-227), named "Script <file>" or
  "Console: <line>"; a script that made just one step (one command or one
  group) keeps that step's name.
- `mesh_set` writes points alone (same count; polygons, UVs and selection
  stay) or points and polygons (the mesh is rebuilt; UV maps, vertex maps
  and component selection go). The same edit is the command
  `operandi.mesh.setData` (MCP `command_run`).
- `put_items(entries, label, instances=False)` creates and changes many
  items (meshes and groups: name, parent, points and polygons or a `weld`
  of CAD-style per-face points, material, tags, visibility, position,
  rotation, scale, `instance_of` for Mesh Instances) as **one** undo step and
  returns their ids. Every command checks and records the whole scene, so
  a bridge bringing in hundreds of objects one command at a time slows
  with the square of the scene; `put_items` builds the meshes on the
  script's thread and costs the app one short edit
  (`crates/operandi-core/src/scene_items/item_put.rs`). With
  `instances=True` copies among the meshes (same polygons, points turned,
  moved, scaled or mirrored) become Mesh Instances of the first.

The MCP bridge's own calls, for agents and scripts that work on an
existing scene (`crates/operandi-mcp/src/script_host.rs`; in the app and
in the bridge's `python_run`, refused elsewhere):

```python
operandi.item_get(item)                    # name, kind, parent, local transform, Mesh Operations
operandi.select("edge", item=cube, edges=[[4, 5], [5, 6]])
operandi.tool_run("edge.chamfer", {"chamfer": {"offset": 0.01}})
operandi.tool_run("poly.loopSlice", {"slice": {"rings": [[4, 5]], "count": 3}})  # three loops at once
operandi.selection_op("loop"); operandi.meshop_set("op:2:1", {"inset": 0.02})
operandi.material_set("Concrete", roughness=0.8)   # makes the Material when the tag has none
operandi.material_get("Concrete"); operandi.shader_tree_get()
operandi.light_set(key, intensity=4); operandi.camera_set(cam, angle_of_view=1.0)
operandi.environment_set(intensity=0.5); operandi.subdivision_set(cube, toggle="subdivision")
```

Keys in bulk and Instancer settings in part:

```python
operandi.keys_set(chair, {"pos.Y": [(0, 0), (12, 0.4), (18, 0.32)]}, slope="auto")  # one undo step
operandi.item_get(instancer)["replicator"]          # point_source, prototype, seed, time ...
operandi.run("operandi.replicator.set", item=instancer, merge=True,
             settings={"time": {"offset": 2.0}})   # only the fields given change
```

A dict or a list holding one as a `run()` argument is passed whole (it
gets the extra pair of braces a typed line needs).

They run the same functions as the MCP tools of the same names, so a
script reaches transforms, component selection and interactive tools
(Bevel, Chamfer, Extrude ...) without leaving Python, and the whole script
is still one undo step.

Items and tags, and kits' own Python (kit API 2, docs/KITS.md):

```python
operandi.items(tag="PLID")                 # [{"id", "name", "kind", "parent", "visible", "selected", "tags"}]
operandi.set_tag(cube, "PLID", 11); operandi.tag(cube, "PLID")
operandi.post(fn, "Label", kit="my_kit")   # from a kit's own thread: fn on Operandi's turn
operandi.every(0.5, fn, "Label", kit="my_kit").stop()
```

## How it runs

Python runs on one thread of its own, started the first time a script
runs. Each call into Operandi is answered by the app between frames, so
the window stays live while a script runs. **Stop** in the console (or
Ctrl+C in its input line, or `operandi.python.stop`) raises
`KeyboardInterrupt` in the script; a script inside a long C call (a sleep)
stops when that call returns. A Python error ends the script with its
traceback in the console (red) and the status line; it never takes the
app down. One script runs at a time.

The interpreter starts isolated: it ignores `PYTHONPATH`, `PYTHONHOME` and
the user's site-packages, and installs no signal handlers.

## Commands

| Command | Class | What it does |
|---|---|---|
| `operandi.python.console [open:toggle/true/false]` | UI | Shows or hides the Script Console |
| `operandi.python.run code:{...}` / `file:<path>` | side effect | Runs Python (one undo step for what it does) |
| `operandi.python.runScript` | UI | Run Script…: chooses a `.py` file and runs it |
| `operandi.python.stop` | UI | Stops the running script |
| `operandi.mesh.setData item? points polygons?` | undoable | Bulk mesh write (K9) |

MCP: `python_run {code}` runs a script on the bridge's editor (headless
commands) and returns what it printed; a Python exception is an error with
its traceback and leaves the scene as it was. In the running app it needs
the switch on. A script sent while another still runs in the app waits for
it on later frames, up to a minute, so the window stays live; after that it
is refused with "A script is already running". A job in a kit's own process
doesn't hold it up.

## Building

- Development: any CPython 3.10+ works through PyO3:
  `PYO3_PYTHON=$(command -v python3) cargo test --workspace --features operandi-app/python`.
  `crates/operandi-python/build.rs` makes such a build start without setup
  (2026-12-01, after "python313.dll not found" on Windows): on Windows it
  copies that Python's `python3XY.dll` and `python3.dll` next to the built
  programs; on Linux operandi-app's build.rs adds libpython's folder to the
  program's rpath. docs/SETUP.md, "Python scripting", has the user-facing
  steps.
- The app bundle carries its own CPython (python-build-standalone,
  relocatable). `scripts/fetch-python.sh` downloads the pinned release
  into `development/python/python` and checks its SHA-256;
  `scripts/bundle-dev.sh` then builds Python in and copies libpython into
  `Contents/Frameworks` and the standard library (without tests, IDLE, Tk
  and pip) into `Contents/Resources/python`. `OPERANDI_PYTHON_BUILD=1`
  fetches first; `OPERANDI_PYTHON_BUILD=0` leaves Python out.
- `scripts/check-bundled-python.sh <app>` checks a built app: its binary
  binds to its own libpython (ahead of the USD bridge, which carries
  Blender's static Python for OpenUSD), and, started briefly with its MCP
  bridge on, the app's own interpreter imports the standard library,
  renders help(operandi) and runs the lines above. `scripts/bundle-dev.sh`
  runs the link check every time and the live one with
  `OPERANDI_PYTHON_CHECK=1`.
- Cloud CI runs clippy and tests with the pinned CPython on macOS, Linux
  and Windows.
- Windows releases and test builds link the x86_64 MSVC import library
  and ship the Python DLLs, `Lib` and `DLLs` beside `Operandi.exe`.
- Linux releases and test builds link the x86_64 GNU build and keep
  libpython and the standard library together under
  `usr/lib/operandi/python` in the AppImage. The executable finds
  libpython through a relative rpath.
- `--check-bundled-python` runs the embedded interpreter headlessly to
  check the standard library, including native modules, `operandi` help
  and the bundled `site-packages` path. See [Release builds](RELEASE_BUILDS.md#verify-bundled-python).
