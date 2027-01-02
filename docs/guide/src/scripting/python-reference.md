<!-- help-ids: ; template: concept ; since: 0.1.0 -->
<!-- Written by crates/operandi-app/src/commands/guide_python_tests.rs from crates/operandi-python/src/operandi.py and the command registry. Don't edit by hand: run OPERANDI_BLESS_GUIDE=1 scripts/check-fast.sh guide_python -->
# Python reference

This page lists everything the `operandi` module offers, the commands a script can ask questions with, and the commands that run scripts. It is made from Operandi's own code, so it matches the version it came with. For how to run a script, see [Python scripting](python.md).

## The `operandi` module

`import operandi` in a script file. In the **Script Console** it is already imported.

### `CommandError` (exception)

A command refused or failed; the message is the command's own.

### `Cancelled` (exception)

Raise it to end the script or kit job and undo everything it did, usually when a progress bar's cancelled is True.

### `operandi.run(command, check=True, **args)`

Runs a command line, e.g. run("operandi.time.set frame:12") or run("operandi.time.set", frame=12).

Returns True, or the command's answer text for a line that answers. operandi.clip.addSequence and clip.addStill return the image they loaded: {"id": 8, "name": "frame_[####]"}. A kit command that answers (answers = true or effect = "query" in its kit.toml) runs at once, as part of this script, and returns its answer as a Python value. A command that refuses or fails raises CommandError with its own message; with check=False it returns False instead.

### `operandi.query(command, **args)`

Runs a query (it changes nothing) and returns its answer: a Python value for a JSON answer, else the text. Raises CommandError when the line isn't a query or the query fails.

### `with operandi.undo_group(name="Script"):`

Every undo step the block makes becomes one, named name. Groups nest: only the outermost one makes the step.

### `operandi.mesh_get(item=None, flat=False, data=False, evaluated=False)`

A mesh item's points and polygons (item space, metres) as {"item", "points", "polygons"}. points is a list of (x, y, z), or with flat=True one memoryview of doubles x0, y0, z0, x1, ...

data=True adds the rest of the mesh in the shapes mesh_set takes: materials (a tag per polygon), parts, kinds, uvs ({map name: per polygon a list of (u, v) per corner, or None}), weights / colors / morphs ({map name: {point index: value}}) and creases. So a script can read a mesh, change part of it and write it back.

evaluated=True reads the mesh after its Mesh Operations, as renders and exports do, instead of the Base Mesh. A mesh without operations gives its own points and polygons.

### `operandi.file_meshes(path)`

Reads the meshes of an interchange file without importing it: the scene, its materials and the undo history stay as they are. Returns {"meshes": [...], "notes": [...]}: per mesh, in the order File > Import would add them, its name, position (the item's world position; an LWO layer's pivot), points, polygons and the data mesh_get(data=True) gives. notes are what an import would report.

### `operandi.material_group(tag)`

The material tag's Material Group and every layer in it, as the scene file saves them: {"group", "layers", "images", "locators"}. images gives the path of each image its texture layers use (by image id); locators each Texture Locator's settings and transform (by item id). Change values and give them back to set_material_group.

### `operandi.set_material_group(tag, data)`

Writes layers back into the material tag's group as one undo step: data holds "group" and/or "layers" in the shape material_group gives. Each layer must already be in that material and keeps its place, kind, image and locator; only its settings change.

### `operandi.file_materials(path)`

Reads the materials of an interchange file without importing it: {"materials": {tag: as material_group gives it}, "notes": [...]}. The scene stays as it is.

### `operandi.mesh_set(points, polygons=None, item=None, materials=None, parts=None, kinds=None, uvs=None, weights=None, colors=None, morphs=None, creases=None)`

Sets a mesh item's points, and its polygons when given, as one undo step. points: a list of (x, y, z), or any buffer of doubles (array("d"), a memoryview) holding x0, y0, z0, x1, ... polygons: lists of point indices. Points alone must keep the point count.

Per-polygon data, in the same step and the same shapes as a Python Mesh Op's Mesh: materials and parts (one name or None per polygon; a None material is Default, or the polygon's own when only points are given; a None part is no part; each new material tag shows in the Shader Tree), kinds ("face", "subdiv", "curve" ... per polygon), uvs ({map name: per polygon a list of (u, v) per corner, or None}), weights / colors / morphs ({map name: {point index: value}}) and creases ([(a, b, weight), ...]). Each one given replaces what the mesh had of that kind.

### `operandi.mesh_read(item=None, evaluated=False, subdivided=False, world=False)`

A mesh item (default the active item) whole, as an operandi.Mesh: points, polygons, materials, parts, UVs, weights, colors, morphs and edge weights. Change it and give it to mesh_write.

evaluated=True gives the result of its Mesh Stack, subdivided=True the smooth surface as displayed (or a level from 0 to 6; `cage_polygons` says which polygon each came from), world=True world positions.

### `operandi.mesh_write(mesh, item=None)`

Puts an operandi.Mesh on a mesh item as one undo step: the item it was read from, or `item`. What the kit didn't touch stays as it is, selection sets and normals included. A mesh made from nothing goes to `item`, or the active item.

Refused when the item changed after the mesh was read. Returns a list of sentences about data that couldn't follow, usually empty.

### `operandi.put_items(entries, label="Put Items", instances=False)`

Creates and changes many items as one undo step and returns their ids, in order. Much faster than one command per item for a bridge bringing a whole file in. Each entry is a dict: item (an id to change; left out makes a new item), kind ("mesh" or "group"), name, parent (an id, or "root"), parent_entry (the index of an earlier or later entry in this list), points and polygons (as for mesh_set), or weld instead of them: {"positions": x, y, z per loop corner as array("f"), "indices": array("i"), "faces": array("i") face id per loop (left out: triangles), "scale": 1.0, "z_up_to_y_up": False}, welded into shared points by Operandi; material (every polygon's material tag, also of a mesh the item already has), tags ({type: value}; "" removes), visible, position, rotation (radians about X, Y and Z, in the item's own Rotation Order, as item_get gives them; a new item's is XYZ) and scale ([x, y, z] each), rotation_order ("XYZ", "ZXY" ...: sets that order), instance_of (a mesh item's id) or instance_of_entry (an entry's index): the item becomes a Mesh Instance showing that mesh; mesh_from or mesh_from_entry instead: it gets its own copy of that mesh (normals, hard edges, UVs), which later edits don't share. instances=True finds copies among the entries' meshes (the same polygons, the points turned, moved, scaled or mirrored) and makes them instances of the first, placed by position, rotation and scale. Any problem refuses the whole call.

### `operandi.cloud_set(points, rotations=None, scales=None, item=None)`

Makes mesh item `item` (default the active item) a points-only cloud for Replicators, as one undo step: points (x, y, z) place the copies, rotations (x, y, z angles in radians, as item rotations) and scales ((x, y, z), or one number for a uniform scale) give each copy its own turn and size, one per point. Point a Replicator's Point Source at the item to place copies there; rewriting a cloud with as many points keeps each copy's random values.

### `operandi.import_file(path)`

Adds the meshes of an interchange file (OBJ, STL, glTF/GLB, PLY, FBX, Alembic, 3MF, USD ...) to the open scene as one undo step, as File > Import does but without a dialog, and returns the new items' ids. The new items become the item selection.

### `operandi.export_file(path, format=None, items=None, local=False, selected=False, smooth=None, sync=True)`

Writes the scene to an interchange file as File > Export does (the format from format, e.g. "obj", "glb", "fbx", "usd", or from the file's extension). The document keeps its own file name and saved state. With items (a list of item ids) only those items are written, in that order; local=True writes each in its own coordinates (no parent, no placement). selected=True instead writes only the selected items, what is under them and the items above them. smooth=True writes smoothed meshes as their smooth shape in formats that hold plain polygons (obj, stl, ply, glb, fbx, abc, 3mf), smooth=False as their rough cage; left out, stl and 3mf are smooth and the others follow the File I/O preference (the cage unless it is on). Returns the export's notes: a list of what it left out or approximated (empty when nothing was). sync=False doesn't wait for the file to reach the disk: it still replaces the old file whole, but a power cut straight after may lose it. Much faster for many files another program reads at once, such as a bridge's (USD files always wait).

### `operandi.select_items(ids, mode="set")`

Selects items by id for Merge Meshes, Parent to Group Locator or Delete: mode "set" makes them the item selection (the first one primary), "add" adds them, "remove" takes them out, "toggle" flips each. One step for the whole list.

### `operandi.scene_info(under=None, name=None, kind=None, within=None, brief=False, history=True, offset=None, limit=None)`

The scene as a dict, as the MCP bridge's scene_info answers: items (id, name, kind, parent, visible, shown, transform, element counts and world bounds), selection, live_tool, symmetry, undo and redo (labels) and references. under (an item id), name ("Crate*"), kind ("mesh") and within ({"min": [x, y, z], "max": [x, y, z]} in metres) choose items; brief and history=False leave things out; offset and limit give a part, with total and, while more remain, next_offset. Changes nothing.

### `operandi.item_get(item, copies=False)`

One item as a dict: id, name, kind, parent, visible and its local transform (translation m, rotation radians about X, Y and Z in rotation_order, scale, shear), plus a mesh's counts and Mesh Operations, as the MCP bridge's item_get answers. An Instancer also answers picked_copies and, with copies=True, its copies (see instancer_copies). Changes nothing.

### `operandi.instancer_copies(item)`

An Instancer's copies as the view shows them: a list of dicts with the instance id, source (item copied), world position (m), rotation (radians XYZ), scale and override (None without one); hidden copies come last with hidden True. Changes nothing.

### `operandi.pick_copies(item, ids, add=False)`

Picks an Instancer's copies by instance id, as a double-click in the view does: tool_run("TransformMove", ...) then moves them and not the Instancer. add=True toggles the ids in the current pick. One undo step.

### `operandi.copy_set(item, id, offset=None, rotation=None, scale=None, hidden=None, variant=None)`

Changes one copy's override (offset m and rotation degrees in its point's frame, scale factors, hidden, variant item id); what isn't given keeps its value. One undo step.

### `operandi.mesh_check(items=None, gap=None, all=None)`

Checks meshes for mistakes, as the MCP bridge's mesh_check does, and changes nothing: for each shown mesh (or `items` and their children) whether it is closed, its open and non-manifold edges, pieces, holes, volume and where it leaks, plus near_misses: pairs of meshes closer than `gap` metres (default 2% of the smaller one's size) without touching. Run it after each step.

### `operandi.select(mode, item=None, vertices=None, edges=None, faces=None, add=False)`

Sets the selection mode ("vertex", "edge", "polygon" or "item") and selects components of `item` (default the active item) by index: vertices [i, ...], edges [[a, b], ...], faces [i, ...]. Replaces the selection unless add is True, which also keeps what is selected on other meshes. One undo step. The item becomes the active one, so tool_run() works on it.

### `operandi.selection(item=None)`

What is selected, as a dict: mode ("vertex", "edge", "polygon", "item", "center" or "pivot"), tag_mode ("material", "part", "selection_set" or None), item (the active item's id, or None), items (every selected item, the active one first), and the active mesh's vertices [i, ...], edges [[a, b], ...] and faces [i, ...] in the order they were picked. Each mode keeps its own list, also while another mode is on, so read the one that mode names. meshes lists the same three for every active mesh: [{"item", "vertices", "edges", "faces"}, ...]. on_stack is None, or components picked on the active mesh's Mesh Stack result: {"level", "vertices", "edges", "faces"}, whose numbers are that result's and not the mesh's. With item, the lists are that mesh's own. Changes nothing.

### `operandi.tool()`

The open tool as a dict, or None with no tool: name (use this one in code; it stays when the label is reworded), label, preset (a tool preset's id, or None), armed (True while it waits for its first click), error (why it shows no result, or None), values (its settings as {name: value}, or None), falloffs [{"type", "mix", "values"}, ...], and action_center and symmetry as the functions of those names give them. Changes nothing.

### `operandi.action_center()`

The Action Center as a dict: name (as its menu says, or None for a mixed pair), center_mode and axis_mode, center [x, y, z] in world metres, axes (the X, Y and Z axes, each a world direction), and groups [{"item", "center", "axes"}, ...]: one per piece under Local, and one per item in Items mode. With a transform tool open they are that tool's, otherwise the ones Move would start with. With nothing to act on, center and axes are None and reason says why. Changes nothing.

### `operandi.work_plane()`

The work plane as a dict: automatic, center [x, y, z], axes (X and Z lie in the plane, Y is its normal) and normal. While automatic is True each view picks its own plane, and the rest are None.

### `operandi.symmetry()`

The Symmetry setting as a dict: on, axis ("x", "y", "z", "arbitrary" or None), normal and offset (the plane is normal . p = offset in the mesh's own space, metres), work_plane and topology.

### `operandi.vertex_maps(item=None)`

The vertex maps edits go to, as a dict: weight (a name or None), morphs and colors (lists of names; edits write the first), item (the mesh read, default the active one) and uv (its current UV map, or None). Weight, morph and color maps are picked by name for every mesh, so a mesh may not have them; mesh_read() gives the values.

### `operandi.falloff_weights(item=None)`

The active falloff's weight for each point of a mesh (default: the active one), in point order, or None with no falloff. Scale an edit by it and the command respects falloff as the tools do.

### `operandi.raycast(origin, direction, near=0.0, far=None, items=None)`

The nearest visible polygon a ray crosses: {"item", "face", "distance", "position", "normal"}, or None for a miss. origin and direction are [x, y, z] in world space (direction can be any length); near and far limit the distance in metres; items tests only those ids. It tests meshes as modelled, not a Mesh Stack's or a subdivision's result, and hidden polygons don't stop the ray.

### `operandi.commands(filter=None)`

Every command's name, or with filter the ones in that area or with that word in their name. Kits' [[command]] ones are in it, their [[python.command]] ones are not.

### `operandi.command_help(name)`

Everything about one command, as a dict: name, area, help, about, usage, example, aliases, args (what a typed line takes), json_args (what it takes without a window), class ("undoable", ...), query (it can answer) and headless (it needs no window). An unknown name raises CommandError.

### `operandi.selection_op(op, **args)`

Grows, shrinks, loops ... the current component selection, as the MCP bridge's selection_op does (op "grow", "shrink", "loop", ...).

### `operandi.tool_run(tool, params=None, falloffs=None, action_center=None, events=None)`

Runs an interactive tool once on the current selection and drops it (one undo step): activate, set params, apply. Parameters not given take the tool's Reset values. Same tools and params as the MCP bridge's tool_run, e.g. tool_run("edge.chamfer", {"chamfer": {"offset": 0.01}}) or tool_run("Bevel", {"inset": 0.02, "shift": 0.01}). A kit's tool that reacts to clicks also takes events, e.g. [{"kind": "press", "position": [0, 0, 0]}, {"kind": "release", "position": [0, 0, 0]}].

### `operandi.meshop_set(op, values)`

Sets options of one Mesh Operation (op is "op:<item>:<op>", as item_get lists them) as its Properties do, one undo step.

### `operandi.keys_set(item, keys, slope=None)`

Writes many keys on one item as one undo step and returns how many keys there were: keys maps a channel name to (frame, value) pairs, e.g. keys_set(chair, {"pos.Y": [(0, 0), (12, 0.4), (18, 0.32)], "rot.Z": [(0, 0), (24, 0.1)]}). slope (auto, smoothFlat, autoFlat, flat, linear, stepped, manual) sets both sides of each key. A key at a frame that has one replaces its value.

### `operandi.material_get(material=None, layer=None)`

One Material's channels and their units, as the MCP bridge's material_get answers: by material tag or Material layer name (default "Default"), or by layer id. Changes nothing.

### `operandi.material_set(material=None, layer=None, **channels)`

Sets a Material's channels by material_get's names (one undo step), e.g. material_set("Concrete", diffuse_color=[0.5, 0.5, 0.5], roughness=0.8). A material tag with no Material yet gets one first, in the same step, so polygons tagged with it (mesh_set materials=...) show it.

### `operandi.shader_tree_get(layer=None)`

The Shader Tree, top row first, or one layer in full.

### `operandi.render_settings_get()`

The final render's settings as a dict: samples, denoise, frame (the picture's size), resolution (the render camera's), render_camera, bloom, glare, exposure, the cycles dict and the rest. units says what each one is measured in. Changes nothing.

### `operandi.render_outputs_get()`

The Shader Tree's Render Outputs as a dict: outputs, top to bottom, each {"output", "name", "effect", "enable", "settings"} (output is its layer id; settings has filename, format, antialiasing and more), and effects, the kinds there are. Changes nothing.

### `operandi.render_settings_set(**settings)`

Changes the final render's settings, named as render_settings_get names them: render_settings_set(samples=256, denoise=True). One undo step.

### `operandi.render_output_set(output=None, effect=None, name=None, enable=None, settings=None)`

Adds a Render Output, or changes the one with layer id `output`, as the bridge's render_output_set does (settings: filename, format ... as render_outputs_get shows them). The answer's "output" is it. One undo step.

### `operandi.preset_save(path, kind, node=None, lights=None, meshes=None, cameras=None)`

Saves a .oppreset file to path. kind: "item" or "assembly" (the selected items), "environment" (lights, meshes, cameras say what goes with it), "renderSettings" or "material" (node is its Shader Tree layer id). The answer has saved, kind and notes.

### `operandi.preset_load(path, group=None)`

Loads a .oppreset file into the scene as one undo step. group is the Shader Tree group a material goes into.

### `operandi.primitive_add(shape, **params)`

Makes a primitive with numbers, as the bridge's primitive_add does: primitive_add("torus", position=[0, 0.5, 0], radius=[1, 0.25, 1]). shape is cube, sphere, cylinder, cone, ellipsoid, torus, capsule, arc or tube; positions and sizes are in metres. One undo step.

### `operandi.layout_check(part, layout=None, layout_file=None, items=None)`

Checks a multi-part build against its layout, as the bridge's layout_check does, and changes nothing.

### `operandi.layout_get(path=None)`

The layout the scene's tagged blocking describes, as the dict layout_check takes; with path, also written there as JSON.

### `operandi.pymeshop_list()`

Every Python Mesh Op in the scene, with its state. Changes nothing.

### `operandi.pymeshop_get(op=None, item=None, include_help=None)`

One Python Mesh Op in full: code, channels, approved, state, error. op is as pymeshop_list gives it, or item is its mesh. Changes nothing.

### `operandi.pymeshop_validate(code, op=None)`

Checks a Python Mesh Op script without running it. Changes nothing.

### `operandi.pymeshop_set_code(code=None, op=None, item=None, preset=None, inputs=None, create_channels=None, force=None)`

Writes a Python Mesh Op's script (adding the op when the mesh has none) as one undo step. It does not approve it: new code runs only once the person approves it in Properties.

### `operandi.pymeshop_channels(op=None, item=None, set=None, remove=None, sync=None)`

Adds, changes or removes a Python Mesh Op's channels, as the bridge's pymeshop_channels does. One undo step.

### `operandi.shader_layer_add(type, **settings)`

Adds a Shader Tree layer of `type` with its settings (one undo step), as the bridge's shader_layer_add does; the answer's "layer" is its id.

### `operandi.shader_layer_set(layer, **settings)`

Sets any Shader Tree layer's settings by id (one undo step).

### `operandi.light_set(item=None, **values)`

Sets light properties as the bridge's light_set does (one undo step); item_get(light) lists them with their units.

### `operandi.camera_set(item=None, **values)`

Sets camera properties as the bridge's camera_set does (one undo step), e.g. camera_set(cam, angle_of_view=1.0).

### `operandi.backdrop_set(item=None, **values)`

Sets Backdrop properties as the bridge's backdrop_set does.

### `operandi.environment_set(**values)`

Sets the environment as the bridge's environment_set does; the answer's "environment" holds its id and values.

### `operandi.subdivision_set(item=None, **values)`

Subdivision levels and polygon kinds, as the bridge's subdivision_set does (one undo step).

### `operandi.create_item(type, name=None, parent=None, position=None, rotation=None, scale=None)`

Adds an item of `type` (a key from command_help item.create, e.g. "mesh", "locator", "camera", "light.area") and returns its id, as one undo step: named `name`, under `parent` (an item id; None: the scene root) and with its local position (m), rotation (radians, XYZ) and scale given as (x, y, z). The new item is selected, as Add Item leaves it.

### `operandi.anim_get(item)`

An item's animation, as the scene file saves it: {"item", "joint", "transform", "pivot", "channels", "rig", "time"}. channels maps a channel name (pos.X ... scl.Z, or another animated channel) to {"curve": {"keys": [...]}, "rest"}; each key has a "time" in whole ticks and a "value" (angles in radians), plus its slopes when they aren't the default. rig lists the constraint pieces that drive the item. time gives the scene's "rate" ([num, den] frames per second), "start", "end", "current" and "ticks_per_second".

### `operandi.anim_set(item, channels=None, remove_rig=None, transform=None, pivot=None)`

Replaces whole channels of an item as one undo step and poses the scene at the current time: channels maps a channel name to {"curve", "rest"} in the shape anim_get gives, or None to remove that channel's keys. remove_rig lists ids of rig pieces (from anim_get's "rig") that drive this item, to remove with their settings. Keys must be in time order, one per time. transform and pivot replace the item's own values, in the shapes anim_get gives; animated channels still pose it.

### `operandi.file_axes()`

How Import turns a Y-up file into the scene (File Import's up axis preference): the three columns of the turn, each [x, y, z].

### `operandi.file_items(path)`

Every item a file would import, read without importing anything: {"items": [...], "notes": [...]}. Each item has the id, name, kind, parent and tags items() gives and the fields anim_get gives. The ids are the file's own and name no item in the scene.

### `operandi.history()`

The undo history: {"mark", "undo", "redo"}. undo lists the steps Edit > Undo would take back, oldest first, and redo the steps Edit > Redo would bring back, next first; each is {"label", "mark"}. mark goes up by one every time a step is recorded (undo and redo leave it alone), and a step's mark is the history's mark when it was recorded, so comparing marks tells whether anything was recorded since. A script's or kit command's steps become one when it ends; that step keeps the mark of the first of them.

### `operandi.undo(steps=1)`

Undoes the last step (or `steps` steps), as Edit > Undo does. Returns True; raises CommandError when there is nothing to undo.

### `operandi.redo(steps=1)`

Redoes the last undone step (or `steps` steps), as Edit > Redo. Returns True; raises CommandError when there is nothing to redo.

### `operandi.set_time(frame)`

Goes to a frame (not an undo step).

### `operandi.set_channel(item, name, value)`

Sets an item channel such as pos.Y, rot.X or scl.Z (one undo step; Auto Key keys it when on).

### `operandi.set_key(item, *names)`

Keys the named channels of item at the current time.

### `operandi.items(tag=None, value=None)`

Every item as a dict: id, name, kind, parent, visible, selected, tags. With tag, only items that have a tag of that type (with value, that value).

### `operandi.tag(item, kind)`

The item's tag of type kind ("" when it has none), as the text stored: a JSON value comes back as its text, not decoded.

### `operandi.tags(item)`

Every tag of the item as {type: value}: its key/value metadata (set with set_tag, found with items(tag=..., value=...)).

### `operandi.set_tag(item, kind, value)`

Sets the item's tag of type kind; "" removes it (one undo step).

### `operandi.scene_snapshot(geometry=None, time=None, lxo=False, transforms=False, matrices=None, maps=None, job=None)`

The evaluated scene for a bridge to an outside renderer, as a dict: time, render size, render camera, every mesh (id, name, parent, visible, world, revision), materials by tag, lights, Replicators as scatters and the environment. Each light also carries what the render snapshot says about it: intensity_unit, dissolve, size, shape, falloff, shadow_color, visibility, light_group, links, a mesh light's mesh and use_mesh_transform, a dome light's radiance (keys a kind doesn't use are left out). geometry: mesh ids (or "all") whose points, polygons, tags, UVs and normals come too. maps: "all" or map names; each geometry mesh then also has "maps", its vertex maps in the mesh's order: name, kind ("uv", "weight", "color"), domain ("point" or "corner", in polygons order), values (None where a map has no value) and, for UV maps, selected. Maps it can't send are listed in "notes". time: seconds, the scene at that moment (the document doesn't move). lxo: True adds "lxo", the records an LXO import kept for kits (plug-in materials, node graphs and settings). matrices: which scatters carry their copies' world rows: None or "all" (every one), "none", or scatter ids. Every scatter has a count and a revision, so a bridge that polls asks for rows only when one changed. transforms: True answers only where things are (camera, lights, meshes' id, visible and world), cheap enough for every tick. job: a render job's id: the scene as it was when that frame started (render_job(folder).scene_snapshot() passes it).

### `operandi.view_camera()`

The active 3D view's eye, in the shape scene_snapshot() gives the render camera (world rows, horizontal fov, projection, ortho_width), with the view's aspect, size and name: for a bridge whose renderer follows the viewport. Only the app answers it.

### `operandi.views()`

Every 3D view, as a list of dicts: view_camera()'s for that view, plus id, active and style (its Display button's text). Only the app answers it.

### `operandi.pick(point=None, view=None)`

What is under a point of a 3D view. point is (x, y) in the view, counted from its top left corner as view_camera()'s size is; without it, the pointer's last place over a view. view is an id from views() (default: the active view for a point, any view for the pointer). Returns None outside the views, else {"view", "x", "y", "origin", "direction", "hit"}: the world ray through the point, and None or the nearest polygon {"item", "face", "distance", "position"}. In Items mode face is None, because what is drawn there can differ from the mesh. Only the app answers it.

### `operandi.snapping()`

Snapping as a dict: on, targets {name: ticked} for the selection mode in use, inner_range and outer_range (screen pixels), and fixed_grid (its size in metres, or None). Only the app answers it.

### `operandi.enabled(line)`

Whether a command line can run now: {"enabled", "reason", "lit"}. reason says why it can't (what its greyed button's tooltip says) and lit is True when its button shows as on. An unknown command raises CommandError. Only the app answers it.

### `operandi.pref(name)`

A preference's value, by the name pref.value takes ("updates.channel"; help pref.value lists them): True or False, a number, text or a list. Percentages are fractions, angles are radians and colors are "#rrggbb", as pref.value takes them. A kit's Preferences page is there too, while the kit is on: "kit.<kit id>.<key>". An unknown name raises CommandError. Only the app answers it.

### `operandi.layout()`

The window's layout as a dict: name, and names (every layout, which run("layout.restore", name) shows). Only the app answers it.

### `operandi.shader_selection()`

The rows selected in the Shader Tree, as a dict: layers (layer ids in the order they were clicked; material_get(layer=) reads one), render (the Render row), environment (None or {"item", "row", "layer"}, row being "item", "material" or "layer") and graph (a node graph's id, or None). Only the app answers it.

### `operandi.node_selection()`

The nodes selected in the Schematic panel used last, as a dict: level (what it shows, like "rig" or "material:12") and nodes (their keys, as query("operandi.graph.query") lists them). Selected wires aren't in it. Only the app answers it.

### `operandi.item_groups()`

The scene's item groups as a dict: picked (the id of the one picked in the Groups tab, or None) and groups, each {"id", "name", "members"} (item ids). Only the app answers it.

### `operandi.paint()`

The paint brush as a dict: tool (the one that is on, or None), command (what turns it on), tip (what operandi.paint.tip calls it) and settings, by the names operandi.paint.set takes: size in screen pixels, colors as [r, g, b], percentages as fractions. With no tool on they are the Airbrush's. Only the app answers it.

### `operandi.render_status()`

Whether a final render runs, as a dict: rendering, path (the file it will write, or None), progress (None or {"samples_done", "samples_total", "paused"}) and last (None before the first render, {"error"} when the last one failed, else its path, width, height, samples, seconds and more). Open the file at last's path for the picture. Only the app answers it.

### `operandi.message(text, title=None, kind="info")`

Shows text in a dialog and waits until it is closed. kind is "info", "warning" or "error"; without a title the dialog is named after the kind, or after the command or script for "info". Without a window (headless, or python_run over the MCP bridge) the text is printed.

### `operandi.ask(text, buttons=("OK", "Cancel"), default=0, title=None)`

Asks a question in a dialog; returns the index of the button pressed. Return presses the first button. Escape, or closing the dialog, presses the one named Cancel, else the last one. Without a window the answer is default.

### `operandi.ask_values(title, fields)`

Asks for values in a dialog; returns {key: value}, or None when it is canceled. fields is a list of dicts written like a kit panel's fields: key, label, kind (distance, angle, percent, number, count, choice, check, text or color), default, min and max for numbers, choices for a choice, and tooltip. Distances are metres, angles degrees, and a choice is the index of its name. The dialog opens with the values last accepted under the same title. Without a window the answer is the defaults. Use pick_file for a path.

### `operandi.pick_file(mode="open", filters=(), start=None, multiple=False, title=None)`

Shows the system's file panel; returns the chosen path, or None when it is canceled. mode is "open", "save" or "folder". filters are the file extensions offered (["exr", "png"]; none offers every file). start is the folder or file to begin at ("~/" is the home folder). With multiple, for "open", the answer is a list of paths. Without a window the answer is None.

### `operandi.status(text)`

Shows text in the status line. It doesn't wait, and a finished script's own message replaces it. Without a window it is printed.

### `operandi.progress(title, total=None)`

Shows a progress window with a Cancel button, for a job of a few seconds or more; it appears once the job has run for half a second. Use it as "with operandi.progress(...) as bar:"; the window goes away when the block ends, or with bar.close(). total is the number of steps; without it the bar only moves. bar.step(text) counts one more step (or by=), bar.set(done, text) says how many are done, and text shows under the bar. bar.cancelled becomes True after Cancel: raise operandi.Cancelled to undo what the job did, or finish normally to keep it. Without a window nothing shows and bar.cancelled stays False.

### `operandi.project_paths()`

The active project, read-only, as a dict: name, root and folders (renders, cache, sourceimages, exports, ...) as full paths; None without a project. For a kit that saves renders or caches where the project keeps them. Only the app answers it.

### `operandi.scene_file()`

Where the open scene is saved, read-only, as a dict: path and name (None before its first save) and modified (it has unsaved changes). For a kit that names what it writes after the scene. Only the app answers it.

### `operandi.write_vdb(path, dims, origin, voxel_size, grids, cutoff=1e-3, serve=False, kit=None)`

Writes grids as an OpenVDB file at path and gives the bytes written.

dims is (nx, ny, nz) voxels, origin the corner of voxel (0, 0, 0) in metres, voxel_size the voxel's width. grids maps a name ("density", "temperature", "flame", "fuel", "vel", ...) to a float32 buffer (a numpy array, array('f'), bytes) of nx*ny*nz values, x fastest, then y, then z; a vec3 grid is ("vec3", buffer) with three values per voxel. Leaves with no voxel further than cutoff from 0 are left out. serve=True also does serve_volume(), so the viewport shows the voxels from memory instead of reading the file back.

Inside a kit's own code (or with kit=) path must lie in one of the kit's [permissions] folders. Bad input raises ValueError, a path outside the folders PermissionError; nothing is written then. The file is written under a temporary name and renamed, so a VDB Volume showing it never reads half a file.

### `operandi.serve_volume(path, dims, origin, voxel_size, grids, cutoff=1e-3, kit=None)`

Hands the viewport these voxels for path from memory, without writing the file: a VDB Volume showing path shows them at once. Same arguments and checks as write_vdb. Until the file is written, Cycles and export see the last written one. The voxels are kept until forget_volume(path), until path is served again or until the kit is turned off; a kit serves at most 64 paths, the oldest is forgotten first. Vec3 grids aren't served (the viewport doesn't draw them).

### `operandi.forget_volume(path, kit=None)`

The viewport reads path from its file again. Only a path this kit (or, outside kits, a script) served is forgotten; gives whether it was.

### `operandi.post(fn, label="Kit", kit=None)`

Runs fn() on Operandi's turn, as its own undo step named label. Any thread may post (a socket thread, a timer); fn itself may call everything in this module. Inside a kit's code kit= is known.

### `operandi.RenderJob`

One frame Operandi asks a kit's renderer for ([[renderer]] with command). Reads the job folder the command was given; everything but scene_snapshot() may be called from any thread.

### `operandi.LiveSession`

A live picture a kit's renderer draws ([[renderer]] with live_command): the Preview window's or a 3D view's. Reads the session folder the command was given. Use one from one thread of yours.

### `operandi.render_job(folder)`

The frame a kit's render command was asked for: its job argument.

### `operandi.live_session(folder)`

The live picture a kit's live command was asked for: its session argument.

### `operandi.every(seconds, fn, label="Kit", kit=None)`

Calls fn() every `seconds` (at least 0.05) on Operandi's turn, each call its own undo step named label. Returns a Timer; a kit's timers stop when it is turned off.

### `operandi.on(kind, fn, items=None, what=None, kit=None)`

Calls fn(event) after something changed, on Operandi's turn; the answer's close() ends it, and so does turning the kit off. kind and what event (a dict) carries besides "kind" and "cause": "item_added" and "item_removed": items [id, ...]. "item_changed": items [{"id", "what"}, ...], what being some of "name", "visibility", "transform" (its own, not its parent's), "hierarchy" (its parent), "mesh", "keys" (its animation) and "channels" (any other setting). "selection_changed": nothing; ask selection(). "mode_changed": mode and was. "material_changed": layers (Shader Tree layer ids) and materials (tags). "tool_changed": tool and was, as tool() names them, or None. "tool_values": tool and values. "time_changed": frame. "playback": playing. "scene_loaded" (opened, new, or another tab) and "scene_saved": path. "render_started": path. "render_finished": path, error (None when it worked) and seconds. "settings_changed": keys, of this kit's own settings. "render_settings_changed" (the Render item): renderer, the one picked now; what, any of "renderer" (another was picked), "settings" (a kit renderer's own) and "shared" (any other row); and settings, the keys that changed by renderer id. Read a value with query("operandi.render.rendererSetting", key=...). These carry nothing but the cause; ask the function named for what is there now: "action_center_changed" (action_center(); the mode, not the centre moving), "work_plane_changed", "symmetry_changed", "snapping_changed", "falloff_changed" (the falloffs themselves), "vertex_maps_changed", "view_changed" (views()), "layout_changed", "preferences_changed" (pref()), "paint_changed", "item_groups_changed", "shader_selection_changed", "node_selection_changed", "channel_selection_changed" (query("operandi.anim.query")) and "history_changed" (history()). They wait for a drag to end. cause is "edit", "undo", "redo", "load", "time", or "kit:<id>" for a kit's own job, so a kit can pass over what it did itself. With items= (a list of ids) and what= (a word or a list) fn hears only about those. Several changes in a row can come as one. An event of kind "resync" means too many were waiting: read again what you need. fn can only read; to edit, it calls post().

### `operandi.settings`

What a kit remembers between sessions. operandi.settings.get(key, default=None) gives a value back, set(key, value) keeps one, remove(key) forgets it and all() gives every one as a dict. Values are what JSON holds: numbers, text, True, False, None, lists and dicts. Each kit has its own, kept in a plain text file, so don't keep passwords there. A row of the kit's Preferences page ([[setting]] in kit.toml) is one of them: get() gives its default until it is changed, and set() refuses a value that doesn't fit it. Inside a kit's code kit= is known; a script gives it. Run without the app, they last only until Python ends.

### `operandi.scene_data`

What a kit keeps in the scene. operandi.scene_data.get(key, default=None) gives a value back, set(key, value) keeps one, remove(key) forgets it and all() gives every one as a dict. Values are what JSON holds: numbers, text, True, False, None, lists and dicts. They are saved with the scene and undone with it, and stay in it when the kit is off or not installed. Each kit has its own; inside a kit's code kit= is known, a script gives it. For what belongs to the person and not to one scene, use operandi.settings.

### `operandi.panel_set(panel, key, value)`

Sets a value of a kit's panel ([[panel]] in kit.toml); key "status" sets its status line ("Connected"). panel is "<kit>.<panel>", or just the panel's id inside the kit's own code.

### `operandi.panel_choices(panel, key, names)`

Gives choice value key of a kit's panel the names in the list names (a renderer's passes, a colour config's views); the chosen one stays when it is still there.

### `operandi.renderer_choices(key, choices, renderer=None)`

Gives the setting key of a kit's renderer new choices while the kit runs (a colour config's views); the setting says choices_change = true. choices is a list of values, or of {"value": ..., "label": ...} dicts, and holds the setting's default. The scene keeps its value. renderer is "<kit>.<renderer>", or just its name inside the kit's own code; without it, the scene's renderer.

### `operandi.panel_hide(panel, keys)`

Shows every value of a kit's panel but the ones in the list keys (a renderer's settings of another kernel); hidden values keep their values. An empty list shows them all.

### `operandi.panel_get(panel, key=None)`

A value of a kit's panel (a number, True/False, a choice's index or text); "status" is its status line. Without key, every value as a dict.

### `operandi.command_state(command, enabled=None, reason=None, lit=None, kit=None)`

Greys or lights every button and menu entry of a kit's own command. enabled=False greys it, with reason as its tooltip, and it can't run until enabled=True; lit=True shows it as on. What you leave out stays as it is. command is "<kit>.<command>", or just the command's name inside the kit's own code. Call it when something changes: Operandi remembers it until the kit stops. Without a window it does nothing.

## Queries

These commands answer a question and change nothing. Ask them with `operandi.query(...)`; a JSON answer comes back as Python lists and dictionaries. `item.channel` and `transform.channel` are queries only when `value` is `"?"`.

| Command | What it answers | Example |
|---|---|---|
| `image.list` | Reports the scene's images: id, name, file path, pixel size and whether each is an image sequence. A script gets them as JSON. | `image.list` |
| `item.channel` | Sets (or with ? reads) one channel of an item or shader layer; one undo step. Channel names are Operandi's own for now. | `item.channel intensity ?` |
| `operandi.acs.bindMap` | Reads a mesh's bind map as JSON: each joint of the rig and the weight map Bind from Maps would give it. | `operandi.acs.bindMap` |
| `operandi.acs.query` | Reads the scene's character rigs as JSON: context, options, modules, guides, joints, controllers, the spline spine's items, controller spaces, bound meshes and retargeting. | `operandi.acs.query` |
| `operandi.action.query` | An action's keys and values, whether it plays or not, as JSON. | `operandi.action.query action:9 frames:0,12,24` |
| `operandi.actionCenter.query` | Reads the Action Center as JSON: its name, and the centre and axes it gives on this selection. | `operandi.actionCenter.query` |
| `operandi.actor.query` | Every actor with its actions and poses, as JSON. | `operandi.actor.query` |
| `operandi.anim.query` | Reads the scene's time settings, playback, pending edits, markers and animated channels with their keys and values, as JSON. | `operandi.anim.query frames:0,12,24` |
| `operandi.audio.query` | Reads the timeline's sound as JSON: the file, whether it is missing, Start Time, Scrub and Mute. | `operandi.audio.query` |
| `operandi.bake.item.query` | Reads the bake items with their settings, lists and what is wrong with them, as JSON. | `operandi.bake.item.query` |
| `operandi.cage.query` | Reads every Cage Deformer step as JSON: its cage, strength and binding. | `operandi.cage.query` |
| `operandi.channel.state` | Reads keyable channels' values and states (static, animated, key, edited, driven, driver), as JSON: an item's, a shader layer's or the listed ones. | `operandi.channel.state item:3` |
| `operandi.command.query` | Reads the commands as JSON: every name, those a filter: matches, or everything about one name:. | `operandi.command.query name:poly.flip` |
| `operandi.curveDeformer.query` | Reads every curve deformer step and where its curve comes from, as JSON. | `operandi.curveDeformer.query` |
| `operandi.eval.graph` | Reads the scene's evaluation graph (who reads whom: time, channels, fields, transforms, shown meshes) as JSON nodes and edges (the Schematic's data). | `operandi.eval.graph` |
| `operandi.falloff.weights` | Reads the active falloff's weight for every point of a mesh as JSON; null with no falloff. | `operandi.falloff.weights` |
| `operandi.graph.canConnect` | Says whether an output port can be wired to an input port, and why not (node graph 1.9, NG-22, NG-34). | `operandi.graph.canConnect from:item:3.pos.X to:piece:7.a` |
| `operandi.graph.groups` | Reads the rig level's groups and their ports as JSON (node graph, NG-53, NG-54). | `operandi.graph.groups` |
| `operandi.graph.kinds` | Reads the kinds of node a level's Add menu makes, with their ports and types, as JSON (node graph 1.9, NG-170). | `operandi.graph.kinds level:rig` |
| `operandi.graph.levels` | Reads the node graph levels and their pages as JSON (node graph 1.9, NG-50). | `operandi.graph.levels` |
| `operandi.graph.ngPorts` | Reads the rig level's nodegraph ports as JSON (node graph, NG-64). | `operandi.graph.ngPorts` |
| `operandi.graph.query` | Reads a level's nodes, ports, wires, groups and stubs as JSON, built from what the canvas draws (node graph 1.9, NG-370..373). | `operandi.graph.query level:rig page:rig/Workspace` |
| `operandi.graph.types` | Reads the node graph's port types, their components and what each connects to, as JSON (node graph 1.9, NG-21). | `operandi.graph.types` |
| `operandi.ik.jointQuery` | Reads a joint's IK settings and limits as JSON (angles in degrees). | `operandi.ik.jointQuery joint:4` |
| `operandi.ik.query` | Reads IK solvers as JSON: chain joints' solved positions and rotations at a time, goal, pole, and whether the goal is met. | `operandi.ik.query` |
| `operandi.item.list` | Reads every item (id, name, kind, parent, visible, selected, tags) as JSON; tag: (and value:) keep only the items with that tag. | `operandi.item.list tag:PLID` |
| `operandi.kit.check` | Reads a kit written for the reference app (path: folder or .zip) without running anything and reports each part: works, partly, not yet (with the step) or never, where it came from, and the command names it uses that Operandi doesn't have. format:json gives the same report as JSON. | `operandi.kit.check path:/nonexistent/reference_kit` |
| `operandi.kit.panelGet` | Reads a kit panel's values as JSON (panel:&lt;kit>.&lt;panel>, key: for one value; status is its status line). | `operandi.kit.panelGet panel:command_macro.pair key:status` |
| `operandi.multires.query` | Reads the active mesh's multiresolution levels as JSON. | `operandi.multires.query` |
| `operandi.muscle.query` | Reads the scene's muscles and the meshes that ride them as JSON: values, length, fatness and radius now. | `operandi.muscle.query` |
| `operandi.physics.events` | Reads what happened in the simulated frames: impacts and broken constraints, as JSON. | `operandi.physics.events minImpulse:50` |
| `operandi.physics.points` | Reads a simulated item's points at a frame, with their values, as JSON. | `operandi.physics.points item:12 frame:48 every:10 limit:200` |
| `operandi.physics.query` | Reads every Dynamics Solver and physics body, with the cache's state, as JSON. | `operandi.physics.query` |
| `operandi.physics.rules` | Reads the simulation rules that change one item, as JSON. | `operandi.physics.rules item:12` |
| `operandi.render.renderers` | Lists the renderers the Renderer choice offers as JSON: id, label, kit, available on this computer, missing, outputs. | `operandi.render.renderers` |
| `operandi.render.snapshot` | Writes the render snapshot (ORS) the scene's renderer would read for the current frame (or frame:) into a folder, without rendering; for kit authors (docs/guide/src/kits/ors.md). Needs a render camera. | `operandi.render.snapshot path:/nonexistent/snapshot` |
| `operandi.rig.query` | Reads the rig pieces (all, or one item's) with their channels, inputs, outputs and state, and the item's evaluated world, driven channels and pivot, as JSON. | `operandi.rig.query` |
| `operandi.rig.schematic` | Reads the Schematic's nodes (items and rig pieces), their ports and wires as JSON. | `operandi.rig.schematic` |
| `operandi.rig.workspaces` | Reads the Schematic workspaces and their node places as JSON. | `operandi.rig.workspaces` |
| `operandi.scene.raycast` | Reads the nearest visible polygon a world ray crosses as JSON; null for a miss. | `operandi.scene.raycast origin:[0,5,0] direction:[0,-1,0]` |
| `operandi.scene.sample` | Reads chosen items' world matrices, and cameras' lenses and lights' values, on every frame of a range as JSON, for exporters that bake animation; the document's time doesn't move. | `operandi.scene.sample items:12,14 start:0 end:120` |
| `operandi.scene.snapshot` | Reads the evaluated scene for a bridge to an outside renderer as JSON: render size, render camera, shown meshes with world matrix and revision, materials by tag, environment, lights, Replicators as scatters, Render Outputs; geometry: adds points, polygons, tags, UVs and normals; maps: all (or map names) adds those meshes' vertex maps. | `operandi.scene.snapshot geometry:all` |
| `operandi.selection.query` | Reads what is selected as JSON: the mode, the active item, the selected items and each active mesh's vertices, edges and polygons; item: reads one mesh's. | `operandi.selection.query` |
| `operandi.shader.tree` | Reads the Shader Tree's layers as JSON, top row first: id (layer), parent, depth, name, type, enable, library; a Material Group its tag_type and tag, a kit's material its kit kind. | `operandi.shader.tree` |
| `operandi.skel.query` | Reads the skeleton's joints as JSON: parent, children, first child, world position, bone length and axes. | `operandi.skel.query` |
| `operandi.skin.query` | Reads a bound mesh's skin as JSON: channels and joints; with vertex, its weights and deformed position at a time. | `operandi.skin.query vertex:0` |
| `operandi.symmetry.query` | Reads the Symmetry setting as JSON. | `operandi.symmetry.query` |
| `operandi.tool.query` | Reads the open tool as JSON: its name, values, falloffs, Action Center and Symmetry; null with no tool. | `operandi.tool.query` |
| `operandi.vertexMap.query` | Reads the picked weight, morph, colour and UV maps as JSON. | `operandi.vertexMap.query` |
| `operandi.weight.query` | Reads weight maps as JSON: the mesh's maps, one map's values, or every map's value at a point. | `operandi.weight.query vertex:0` |
| `operandi.workPlane.query` | Reads the work plane as JSON: automatic, or its centre and axes. | `operandi.workPlane.query` |
| `transform.channel` | Sets (or with ? reads) one transform channel: pos.X/Y/Z, rot.X/Y/Z, scl.X/Y/Z, shearXY/XZ/YZ; one undo step. | `transform.channel name:scl.X value:2` |

## Script commands

The commands behind the **Script Console** and **System > Run Script…**. You can put them on a button or a menu like any other command. A script can't run these itself: a script can't start another script.

| Command | What it does |
|---|---|
| `operandi.python.console [open:toggle\|true\|false]` | Shows or hides the Script Console. |
| `operandi.python.run [code:text] [file:path]` | Runs Python: code:{...} or file:&lt;path.py>. The script is one undo step; its output goes to the Script Console. |
| `operandi.python.runScript` | Run Script…: chooses a .py file (starting in the project's scripts folder, else the Scripts folder) and runs it. |
| `operandi.python.stop` | Stops the running script (KeyboardInterrupt); Ctrl+C in the Script Console does the same. |

The bulk mesh write that `operandi.mesh_set` makes is also a command of its own, for the test bridge and typed lines:

| Command | What it does |
|---|---|
| `operandi.mesh.setData [item:integer] points:array [polygons:array] [materials:array] [parts:array] [kinds:array] [uvs:object] [weights:object] [colors:object] [morphs:object] [creases:array]` | Set Mesh Data: replaces a mesh item's points, and its polygons when given, as one undo step (scripts, K9). |
