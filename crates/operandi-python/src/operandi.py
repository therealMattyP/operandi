# SPDX-License-Identifier: MIT
# Copyright (c) 2026 the Operandi contributors. Part of the kit SDK; see
# LICENSE-SDK at the repository root.
"""Operandi scripting.

Every call goes through the same commands as the command line, menus and
the MCP bridge, so whatever a script does a person could type.

    import operandi
    operandi.run("operandi.time.set frame:12")
    with operandi.undo_group("Bounce"):
        operandi.run("transform.channel name:pos.Y value:2")
        operandi.run("operandi.key.set channels:1:pos.Y")
    print(operandi.query("operandi.anim.query"))
"""

import contextlib as _contextlib
import json as _json

import _operandi
from operandi_mesh import Mesh  # noqa: F401 (operandi.Mesh)


class CommandError(Exception):
    """A command refused or failed; the message is the command's own."""


class Cancelled(Exception):
    """Raise it to end the script or kit job and undo everything it did,
    usually when a progress bar's cancelled is True."""


def _braces_pair(text):
    """Whether every brace in text has its partner, in order."""
    depth = 0
    for c in text:
        depth += (c == "{") - (c == "}")
        if depth < 0:
            return False
    return depth == 0


def _quoted(text):
    """text as one word of a command line, which reads back as exactly
    text. A line reads {...} and "..." as grouping and drops the marks;
    inside braces a quote is plain text, and inside quotes a brace is."""
    if text and not any(c.isspace() or c in '{}"' for c in text):
        return text
    if _braces_pair(text):
        return "{" + text + "}"
    # An uneven brace can't sit inside braces: quote the text around each
    # double quote, and put the double quotes themselves in braces.
    return '{"}'.join(f'"{part}"' if part else "" for part in text.split('"'))


def _line(command, args):
    parts = [command]
    for key, value in args.items():
        if isinstance(value, bool):
            value = "true" if value else "false"
        elif isinstance(value, (list, dict)):
            value = _json.dumps(value, separators=(",", ":"))
        parts.append(f"{key}:{_quoted(str(value))}")
    return " ".join(parts)


def run(command, check=True, **args):
    """Runs a command line, e.g. run("operandi.time.set frame:12") or
    run("operandi.time.set", frame=12).

    Returns True, or the command's answer text for a line that answers.
    operandi.clip.addSequence and clip.addStill return the image they
    loaded: {"id": 8, "name": "frame_[####]"}. A
    kit command that answers (answers = true or effect = "query" in its kit.toml) runs at once,
    as part of this script, and returns its answer as a Python value.
    A command that refuses or fails raises CommandError with its own
    message; with check=False it returns False instead.
    """
    ok, text = _operandi.call("run", _line(command, args))
    if ok in ("answer", "kit"):
        try:
            return _kit_value(ok, text)
        except CommandError:
            if check:
                raise
            return False
    if not ok:
        if check:
            raise CommandError(text)
        return False
    return True if text is None else text


def _kit_value(how, text):
    """What a kit's command answers: it ran elsewhere ("answer"), or its
    function is called here ("kit")."""
    if how == "answer":
        return _json.loads(text) if text else None
    return _kit_answer(**_json.loads(text))


def query(command, **args):
    """Runs a query (it changes nothing) and returns its answer: a Python
    value for a JSON answer, else the text. Raises CommandError when the
    line isn't a query or the query fails."""
    ok, text = _operandi.call("query", _line(command, args))
    if ok in ("answer", "kit"):
        return _kit_value(ok, text)
    if not ok:
        raise CommandError(text)
    try:
        return _json.loads(text)
    except (TypeError, ValueError):
        return text


@_contextlib.contextmanager
def undo_group(name="Script"):
    """Every undo step the block makes becomes one, named name. Groups
    nest: only the outermost one makes the step."""
    ok, text = _operandi.call("group_begin", name)
    if not ok:
        raise CommandError(text)
    try:
        yield
    finally:
        _operandi.call("group_end", "")


def mesh_get(item=None, flat=False, data=False, evaluated=False):
    """A mesh item's points and polygons (item space, metres) as
    {"item", "points", "polygons"}. points is a list of (x, y, z), or with
    flat=True one memoryview of doubles x0, y0, z0, x1, ...

    data=True adds the rest of the mesh in the shapes mesh_set takes:
    materials (a tag per polygon), parts, kinds, uvs ({map name: per
    polygon a list of (u, v) per corner, or None}), weights / colors /
    morphs ({map name: {point index: value}}) and creases. So a script can
    read a mesh, change part of it and write it back.

    evaluated=True reads the mesh after its Mesh Operations, as renders and
    exports do, instead of the Base Mesh. A mesh without operations gives
    its own points and polygons."""
    ok, found, points, polygons = _operandi.mesh_get(item, flat, evaluated)
    if not ok:
        raise CommandError(found)
    if flat:
        points = memoryview(points).cast("d")
    out = {"item": found, "points": points, "polygons": polygons}
    if data:
        ok, text = _operandi.mesh_extra(found, evaluated)
        if not ok:
            raise CommandError(text)
        extra = _json.loads(text)
        for key in ("weights", "colors", "morphs"):
            # JSON object keys are text; give point indices back as numbers.
            extra[key] = {m: {int(p): v for p, v in d.items()}
                          for m, d in extra.get(key, {}).items()}
        out.update(extra)
    return out


def file_meshes(path):
    """Reads the meshes of an interchange file without importing it: the
    scene, its materials and the undo history stay as they are. Returns
    {"meshes": [...], "notes": [...]}: per mesh, in the order File > Import
    would add them, its name, position (the item's world position; an LWO
    layer's pivot), points, polygons and the data mesh_get(data=True)
    gives. notes are what an import would report."""
    ok, text = _operandi.file_meshes(str(path))
    if not ok:
        raise CommandError(text)
    out = _json.loads(text)
    for mesh in out["meshes"]:
        for key in ("weights", "colors", "morphs"):
            mesh[key] = {m: {int(p): v for p, v in d.items()}
                         for m, d in mesh.get(key, {}).items()}
    return out


def material_group(tag):
    """The material tag's Material Group and every layer in it, as the
    scene file saves them: {"group", "layers", "images", "locators"}.
    images gives the path of each image its texture layers use (by image
    id); locators each Texture Locator's settings and transform (by item
    id). Change values and give them back to set_material_group."""
    ok, text = _operandi.material_get(str(tag))
    if not ok:
        raise CommandError(text)
    return _json.loads(text)


def set_material_group(tag, data):
    """Writes layers back into the material tag's group as one undo step:
    data holds "group" and/or "layers" in the shape material_group gives.
    Each layer must already be in that material and keeps its place, kind,
    image and locator; only its settings change."""
    ok, text = _operandi.material_set(str(tag), _json.dumps(data))
    if not ok:
        raise CommandError(text)


def file_materials(path):
    """Reads the materials of an interchange file without importing it:
    {"materials": {tag: as material_group gives it}, "notes": [...]}. The
    scene stays as it is."""
    ok, text = _operandi.file_materials(str(path))
    if not ok:
        raise CommandError(text)
    return _json.loads(text)


def mesh_set(points, polygons=None, item=None, materials=None, parts=None, kinds=None, uvs=None, weights=None, colors=None, morphs=None, creases=None):
    """Sets a mesh item's points, and its polygons when given, as one undo
    step. points: a list of (x, y, z), or any buffer of doubles (array("d"),
    a memoryview) holding x0, y0, z0, x1, ... polygons: lists of point
    indices. Points alone must keep the point count.

    Per-polygon data, in the same step and the same shapes as a Python
    Mesh Op's Mesh: materials and parts (one name or None per polygon;
    a None material is Default, or the polygon's own when only points are
    given; a None part is no part; each new material tag shows in the
    Shader Tree), kinds ("face", "subdiv", "curve" ... per polygon), uvs
    ({map name: per polygon a list of (u, v) per corner, or None}), weights / colors / morphs ({map name: {point
    index: value}}) and creases ([(a, b, weight), ...]). Each one given
    replaces what the mesh had of that kind."""
    data = {k: v for k, v in (
        ("materials", materials), ("parts", parts), ("kinds", kinds),
        ("uvs", uvs), ("weights", weights), ("colors", colors),
        ("morphs", morphs), ("creases", creases)) if v is not None}
    for key in ("weights", "colors", "morphs"):
        if key in data:
            # JSON object keys are text; point indices go as strings.
            data[key] = {m: {str(p): v for p, v in d.items()}
                         for m, d in data[key].items()}
    encoded = _json.dumps(data) if data else None
    ok, text = _operandi.mesh_set(points, polygons, item, encoded)
    if not ok:
        raise CommandError(text)


def mesh_read(item=None, evaluated=False, subdivided=False, world=False):
    """A mesh item (default the active item) whole, as an operandi.Mesh:
    points, polygons, materials, parts, UVs, weights, colors, morphs and
    edge weights. Change it and give it to mesh_write.

    evaluated=True gives the result of its Mesh Stack, subdivided=True the
    smooth surface as displayed (or a level from 0 to 6; `cage_polygons` says
    which polygon each came from), world=True world positions."""
    ok, packet = _operandi.packet_read(item, evaluated, subdivided, world)
    if not ok:
        raise CommandError(packet)
    return Mesh._read(packet)


def mesh_write(mesh, item=None):
    """Puts an operandi.Mesh on a mesh item as one undo step: the item it
    was read from, or `item`. What the kit didn't touch stays as it is,
    selection sets and normals included. A mesh made from nothing goes to
    `item`, or the active item.

    Refused when the item changed after the mesh was read. Returns a list
    of sentences about data that couldn't follow, usually empty."""
    if not isinstance(mesh, Mesh):
        raise TypeError("mesh_write takes an operandi.Mesh (mesh_set takes lists)")
    if item is None:
        if mesh.item is not None and not mesh._basis:
            raise CommandError("This mesh isn't the item's own (evaluated, subdivided or in "
                               "world space): give the item to write it to")
        item = mesh.item
    source = mesh.item if mesh._basis else None
    error, basis, notes = _operandi.packet_write(mesh._write(source is not None), source, item)
    if error:
        raise CommandError(error)
    if source is not None and item == source and basis is not None:
        mesh._written(basis)
    return notes


def put_items(entries, label="Put Items", instances=False):
    """Creates and changes many items as one undo step and returns their
    ids, in order. Much faster than one command per item for a bridge
    bringing a whole file in. Each entry is a dict:
    item (an id to change; left out makes a new item), kind ("mesh" or
    "group"), name, parent (an id, or "root"), parent_entry (the index of
    an earlier or later entry in this list), points and polygons (as for
    mesh_set), or weld instead of them: {"positions": x, y, z per loop
    corner as array("f"), "indices": array("i"), "faces": array("i") face
    id per loop (left out: triangles), "scale": 1.0, "z_up_to_y_up":
    False}, welded into shared points by Operandi; material (every
    polygon's material tag, also of a mesh the item already has), tags ({type: value}; "" removes), visible,
    position, rotation (radians about X, Y and Z, in the item's own
    Rotation Order, as item_get gives them; a new item's is XYZ) and scale
    ([x, y, z] each), rotation_order ("XYZ", "ZXY" ...: sets that order),
    instance_of (a mesh item's id) or instance_of_entry (an entry's
    index): the item becomes a Mesh Instance showing that mesh;
    mesh_from or mesh_from_entry instead: it gets its own copy of that
    mesh (normals, hard edges, UVs), which later edits don't share.
    instances=True finds copies among the entries' meshes (the same
    polygons, the points turned, moved, scaled or mirrored) and makes them
    instances of the first, placed by position, rotation and scale.
    Any problem refuses the whole call."""
    ok, text = _operandi.put_items(label, list(entries), instances)
    if not ok:
        raise CommandError(text)
    return [int(i) for i in text.split()] if text else []


def cloud_set(points, rotations=None, scales=None, item=None):
    """Makes mesh item `item` (default the active item) a points-only
    cloud for Replicators, as one undo step: points (x, y, z) place the
    copies, rotations (x, y, z angles in radians, as item rotations) and
    scales ((x, y, z), or one number for a uniform scale) give each copy
    its own turn and size, one per point. Point a Replicator's Point
    Source at the item to place copies there; rewriting a cloud with as
    many points keeps each copy's random values."""
    args = {"points": [list(p) for p in points]}
    if item is not None:
        args["item"] = item
    if rotations is not None:
        args["rotations"] = [list(r) for r in rotations]
    if scales is not None:
        args["scales"] = [s if isinstance(s, (int, float)) else list(s)
                          for s in scales]
    run("operandi.cloud.set", **args)


def _item_ids():
    return {i["id"] for i in items()}


def import_file(path):
    """Adds the meshes of an interchange file (OBJ, STL, glTF/GLB, PLY,
    FBX, Alembic, 3MF, USD ...) to the open scene as one undo step, as
    File > Import does but without a dialog, and returns the new items'
    ids. The new items become the item selection."""
    before = _item_ids()
    run("operandi.scene.import", filename=str(path))
    return sorted(_item_ids() - before)


def export_file(path, format=None, items=None, local=False, selected=False, smooth=None, sync=True):
    """Writes the scene to an interchange file as File > Export does (the
    format from format, e.g. "obj", "glb", "fbx", "usd", or from the
    file's extension). The document keeps its own file name and saved
    state. With items (a list of item ids) only those items are written,
    in that order; local=True writes each in its own coordinates (no
    parent, no placement). selected=True instead writes only the selected
    items, what is under them and the items above them. smooth=True
    writes smoothed meshes as their smooth shape in formats that hold
    plain polygons (obj, stl, ply, glb, fbx, abc, 3mf), smooth=False as
    their rough cage; left out, stl and 3mf are smooth and the others
    follow the File I/O preference (the cage unless it is on). Returns
    the export's notes: a list of what it left out or approximated (empty
    when nothing was). sync=False doesn't wait for the file to reach the
    disk: it still replaces the old file whole, but a power cut straight
    after may lose it. Much faster for many files another program reads
    at once, such as a bridge's (USD files always wait)."""
    args = {"filename": str(path)}
    if format is not None:
        args["format"] = format
    if items is not None:
        args["items"] = ",".join(str(int(i)) for i in items)
    if local:
        args["local"] = True
    if selected:
        args["selected"] = True
    if smooth is not None:
        args["smooth"] = bool(smooth)
    if not sync:
        args["sync"] = False
    ok, text = _operandi.export(_json.dumps(args))
    if not ok:
        raise CommandError(text)
    return _json.loads(text)

def select_items(ids, mode="set"):
    """Selects items by id for Merge Meshes, Parent to Group Locator or
    Delete: mode "set" makes them the item selection (the first one
    primary), "add" adds them, "remove" takes them out, "toggle" flips
    each. One step for the whole list."""
    ids = list(ids)
    with undo_group("Select Items"):
        if mode == "set":
            run("select.item")
            mode = "add"
        # The last one added is the primary one, so the first id goes last.
        for item in (ids[1:] + ids[:1] if mode == "add" else ids):
            run("select.item", item=item, mode=mode)


def _bridge(name, args):
    """Runs one of the MCP bridge's calls by name and returns its JSON
    answer as a Python value (None when it answers nothing)."""
    args = {k: v for k, v in args.items() if v is not None}
    ok, text = _operandi.call("bridge", name + " " + _json.dumps(args))
    if not ok:
        raise CommandError(text)
    return _json.loads(text) if text else None


def scene_info(under=None, name=None, kind=None, within=None, brief=False, history=True, offset=None, limit=None):
    """The scene as a dict, as the MCP bridge's scene_info answers: items
    (id, name, kind, parent, visible, shown, transform, element counts and
    world bounds), selection, live_tool, symmetry, undo and redo (labels)
    and references. under (an item id), name ("Crate*"), kind ("mesh") and
    within ({"min": [x, y, z], "max": [x, y, z]} in metres) choose items;
    brief and history=False leave things out; offset and limit give a part,
    with total and, while more remain, next_offset. Changes nothing."""
    args = {"under": under, "name": name, "kind": kind, "within": within,
            "offset": offset, "limit": limit}
    args = {k: v for k, v in args.items() if v is not None}
    if brief:
        args["brief"] = True
    if not history:
        args["history"] = False
    return _bridge("scene_info", args)


def item_get(item, copies=False):
    """One item as a dict: id, name, kind, parent, visible and its local
    transform (translation m, rotation radians about X, Y and Z in
    rotation_order, scale, shear), plus a
    mesh's counts and Mesh Operations, as the MCP bridge's item_get
    answers. An Instancer also answers picked_copies and, with
    copies=True, its copies (see instancer_copies). Changes nothing."""
    args = {"item": int(item)}
    if copies:
        args["copies"] = True
    return _bridge("item_get", args)


def instancer_copies(item):
    """An Instancer's copies as the view shows them: a list of dicts with
    the instance id, source (item copied), world position (m), rotation
    (radians XYZ), scale and override (None without one); hidden copies
    come last with hidden True. Changes nothing."""
    return item_get(item, copies=True)["copies"]["list"]


def pick_copies(item, ids, add=False):
    """Picks an Instancer's copies by instance id, as a double-click in the
    view does: tool_run("TransformMove", ...) then moves them and not the
    Instancer. add=True toggles the ids in the current pick. One undo
    step."""
    run("operandi.replicator.pickCopies", item=int(item), ids=[int(i) for i in ids], add=bool(add))


def copy_set(item, id, offset=None, rotation=None, scale=None, hidden=None, variant=None):
    """Changes one copy's override (offset m and rotation degrees in its
    point's frame, scale factors, hidden, variant item id); what isn't
    given keeps its value. One undo step."""
    values = {"offset": offset, "rotation": rotation, "scale": scale, "hidden": hidden, "variant": variant}
    values = {k: v for k, v in values.items() if v is not None}
    settings = {"overrides": {str(int(id)): values}}
    run("operandi.replicator.set", item=int(item), merge=True, settings=settings)


def mesh_check(items=None, gap=None, all=None):
    """Checks meshes for mistakes, as the MCP bridge's mesh_check does,
    and changes nothing: for each shown mesh (or `items` and their
    children) whether it is closed, its open and non-manifold edges,
    pieces, holes, volume and where it leaks, plus near_misses: pairs of
    meshes closer than `gap` metres (default 2% of the smaller one's size)
    without touching. Run it after each step."""
    return _bridge("mesh_check", {"items": None if items is None else [int(i) for i in items],
                                  "gap": gap, "all": all})


def select(mode, item=None, vertices=None, edges=None, faces=None, add=False):
    """Sets the selection mode ("vertex", "edge", "polygon" or "item") and
    selects components of `item` (default the active item) by index:
    vertices [i, ...], edges [[a, b], ...], faces [i, ...]. Replaces the
    selection unless add is True, which also keeps what is selected on
    other meshes. One undo step. The item becomes the active one, so
    tool_run() works on it."""
    return _bridge("select", {"mode": mode, "item": item, "vertices": vertices,
                              "edges": edges, "faces": faces, "add": add or None})


def selection(item=None):
    """What is selected, as a dict: mode ("vertex", "edge", "polygon",
    "item", "center" or "pivot"), tag_mode ("material", "part",
    "selection_set" or None), item (the active item's id, or None), items
    (every selected item, the active one first), and the active mesh's
    vertices [i, ...], edges [[a, b], ...] and faces [i, ...] in the order
    they were picked. Each mode keeps its own list, also while another
    mode is on, so read the one that mode names.
    meshes lists the same three for every active mesh: [{"item",
    "vertices", "edges", "faces"}, ...]. on_stack is None, or components
    picked on the active mesh's Mesh Stack result: {"level", "vertices",
    "edges", "faces"}, whose numbers are that result's and not the
    mesh's. With item, the lists are that mesh's own. Changes nothing."""
    args = {} if item is None else {"item": int(item)}
    return query("operandi.selection.query", **args)


def tool():
    """The open tool as a dict, or None with no tool: name (use this one
    in code; it stays when the label is reworded), label, preset (a tool
    preset's id, or None), armed (True while it waits for its first
    click), error (why it shows no result, or None), values (its settings
    as {name: value}, or None), falloffs [{"type", "mix", "values"}, ...],
    and action_center and symmetry as the functions of those names give
    them. Changes nothing."""
    return query("operandi.tool.query")


def action_center():
    """The Action Center as a dict: name (as its menu says, or None for a
    mixed pair), center_mode and axis_mode, center [x, y, z] in world
    metres, axes (the X, Y and Z axes, each a world direction), and groups
    [{"item", "center", "axes"}, ...]: one per piece under Local, and one
    per item in Items mode. With a transform tool open they are that
    tool's, otherwise the ones Move would start with. With nothing to act
    on, center and axes are None and reason says why. Changes nothing."""
    return query("operandi.actionCenter.query")


def work_plane():
    """The work plane as a dict: automatic, center [x, y, z], axes (X and
    Z lie in the plane, Y is its normal) and normal. While automatic is
    True each view picks its own plane, and the rest are None."""
    return query("operandi.workPlane.query")


def symmetry():
    """The Symmetry setting as a dict: on, axis ("x", "y", "z",
    "arbitrary" or None), normal and offset (the plane is normal . p =
    offset in the mesh's own space, metres), work_plane and topology."""
    return query("operandi.symmetry.query")


def vertex_maps(item=None):
    """The vertex maps edits go to, as a dict: weight (a name or None),
    morphs and colors (lists of names; edits write the first), item (the
    mesh read, default the active one) and uv (its current UV map, or
    None). Weight, morph and color maps are picked by name for every mesh,
    so a mesh may not have them; mesh_read() gives the values."""
    args = {} if item is None else {"item": int(item)}
    return query("operandi.vertexMap.query", **args)


def falloff_weights(item=None):
    """The active falloff's weight for each point of a mesh (default: the
    active one), in point order, or None with no falloff. Scale an edit by
    it and the command respects falloff as the tools do."""
    args = {} if item is None else {"item": int(item)}
    return query("operandi.falloff.weights", **args)


def raycast(origin, direction, near=0.0, far=None, items=None):
    """The nearest visible polygon a ray crosses: {"item", "face",
    "distance", "position", "normal"}, or None for a miss. origin and
    direction are [x, y, z] in world space (direction can be any length);
    near and far limit the distance in metres; items tests only those
    ids. It tests meshes as modelled, not a Mesh Stack's or a
    subdivision's result, and hidden polygons don't stop the ray."""
    args = {"origin": [float(v) for v in origin],
            "direction": [float(v) for v in direction],
            "near": float(near)}
    if far is not None:
        args["far"] = float(far)
    if items is not None:
        args["items"] = [int(i) for i in items]
    return query("operandi.scene.raycast", **args)


def commands(filter=None):
    """Every command's name, or with filter the ones in that area or with
    that word in their name. Kits' [[command]] ones are in it, their
    [[python.command]] ones are not."""
    args = {} if filter is None else {"filter": str(filter)}
    return query("operandi.command.query", **args)


def command_help(name):
    """Everything about one command, as a dict: name, area, help, about,
    usage, example, aliases, args (what a typed line takes), json_args
    (what it takes without a window), class ("undoable", ...), query (it
    can answer) and headless (it needs no window). An unknown name raises
    CommandError."""
    return query("operandi.command.query", name=str(name))


def selection_op(op, **args):
    """Grows, shrinks, loops ... the current component selection, as the
    MCP bridge's selection_op does (op "grow", "shrink", "loop", ...)."""
    return _bridge("selection_op", dict(args, op=op))


def tool_run(tool, params=None, falloffs=None, action_center=None, events=None):
    """Runs an interactive tool once on the current selection and drops it
    (one undo step): activate, set params, apply. Parameters not given take
    the tool's Reset values. Same tools and params as the MCP bridge's
    tool_run, e.g. tool_run("edge.chamfer", {"chamfer": {"offset": 0.01}})
    or tool_run("Bevel", {"inset": 0.02, "shift": 0.01}). A kit's tool that
    reacts to clicks also takes events, e.g. [{"kind": "press", "position":
    [0, 0, 0]}, {"kind": "release", "position": [0, 0, 0]}]."""
    return _bridge("tool_run", {"tool": tool, "params": params, "falloffs": falloffs,
                                "action_center": action_center, "events": events})


def meshop_set(op, values):
    """Sets options of one Mesh Operation (op is "op:<item>:<op>", as
    item_get lists them) as its Properties do, one undo step."""
    return _bridge("meshop_set", {"op": op, "values": values})


def keys_set(item, keys, slope=None):
    """Writes many keys on one item as one undo step and returns how many
    keys there were: keys maps a channel name to (frame, value) pairs,
    e.g. keys_set(chair, {"pos.Y": [(0, 0), (12, 0.4), (18, 0.32)],
    "rot.Z": [(0, 0), (24, 0.1)]}). slope (auto, smoothFlat, autoFlat,
    flat, linear, stepped, manual) sets both sides of each key. A key at
    a frame that has one replaces its value."""
    data = {str(name): [[float(f), float(v)] for f, v in pairs]
            for name, pairs in keys.items()}
    args = {"item": int(item), "keys": data}
    if slope is not None:
        args["slope"] = slope
    run("operandi.key.addMany", **args)
    return sum(len(p) for p in data.values())


def material_get(material=None, layer=None):
    """One Material's channels and their units, as the MCP bridge's
    material_get answers: by material tag or Material layer name
    (default "Default"), or by layer id. Changes nothing."""
    return _bridge("material_get", {"material": material, "layer": layer})


def material_set(material=None, layer=None, **channels):
    """Sets a Material's channels by material_get's names (one undo step),
    e.g. material_set("Concrete", diffuse_color=[0.5, 0.5, 0.5],
    roughness=0.8). A material tag with no Material yet gets one first, in
    the same step, so polygons tagged with it (mesh_set materials=...)
    show it."""
    return _bridge("material_set", dict(channels, material=material, layer=layer))


def shader_tree_get(layer=None):
    """The Shader Tree, top row first, or one layer in full."""
    return _bridge("shader_tree_get", {"layer": layer})


def render_settings_get():
    """The final render's settings as a dict: samples, denoise, frame (the
    picture's size), resolution (the render camera's), render_camera, bloom,
    glare, exposure, the cycles dict and the rest. units says what each one
    is measured in. Changes nothing."""
    return _bridge("render_settings_get", {})


def render_outputs_get():
    """The Shader Tree's Render Outputs as a dict: outputs, top to bottom,
    each {"output", "name", "effect", "enable", "settings"} (output is its
    layer id; settings has filename, format, antialiasing and more), and
    effects, the kinds there are. Changes nothing."""
    return _bridge("render_outputs_get", {})


def render_settings_set(**settings):
    """Changes the final render's settings, named as render_settings_get
    names them: render_settings_set(samples=256, denoise=True). One undo
    step."""
    return _bridge("render_settings_set", settings)


def render_output_set(output=None, effect=None, name=None, enable=None, settings=None):
    """Adds a Render Output, or changes the one with layer id `output`, as
    the bridge's render_output_set does (settings: filename, format ... as
    render_outputs_get shows them). The answer's "output" is it. One undo
    step."""
    return _bridge("render_output_set", {"output": output, "effect": effect, "name": name,
                                         "enable": enable, "settings": settings})


def preset_save(path, kind, node=None, lights=None, meshes=None, cameras=None):
    """Saves a .oppreset file to path. kind: "item" or "assembly" (the
    selected items), "environment" (lights, meshes, cameras say what goes
    with it), "renderSettings" or "material" (node is its Shader Tree layer
    id). The answer has saved, kind and notes."""
    return _bridge("preset_save", {"path": str(path), "kind": kind, "node": node,
                                   "lights": lights, "meshes": meshes, "cameras": cameras})


def preset_load(path, group=None):
    """Loads a .oppreset file into the scene as one undo step. group is the
    Shader Tree group a material goes into."""
    return _bridge("preset_load", {"path": str(path), "group": group})


def primitive_add(shape, **params):
    """Makes a primitive with numbers, as the bridge's primitive_add does:
    primitive_add("torus", position=[0, 0.5, 0], radius=[1, 0.25, 1]).
    shape is cube, sphere, cylinder, cone, ellipsoid, torus, capsule, arc or
    tube; positions and sizes are in metres. One undo step."""
    return _bridge("primitive_add", {"shape": shape, "params": params})


def layout_check(part, layout=None, layout_file=None, items=None):
    """Checks a multi-part build against its layout, as the bridge's
    layout_check does, and changes nothing."""
    return _bridge("layout_check", {"part": part, "layout": layout,
                                    "layout_file": layout_file, "items": items})


def layout_get(path=None):
    """The layout the scene's tagged blocking describes, as the dict
    layout_check takes; with path, also written there as JSON."""
    return _bridge("layout_get", {"path": path})


def pymeshop_list():
    """Every Python Mesh Op in the scene, with its state. Changes nothing."""
    return _bridge("pymeshop_list", {})


def pymeshop_get(op=None, item=None, include_help=None):
    """One Python Mesh Op in full: code, channels, approved, state, error.
    op is as pymeshop_list gives it, or item is its mesh. Changes nothing."""
    return _bridge("pymeshop_get", {"op": op, "item": item, "include_help": include_help})


def pymeshop_validate(code, op=None):
    """Checks a Python Mesh Op script without running it. Changes nothing."""
    return _bridge("pymeshop_validate", {"code": code, "op": op})


def pymeshop_set_code(code=None, op=None, item=None, preset=None, inputs=None, create_channels=None, force=None):
    """Writes a Python Mesh Op's script (adding the op when the mesh has
    none) as one undo step. It does not approve it: new code runs only once
    the person approves it in Properties."""
    return _bridge("pymeshop_set_code", {"code": code, "op": op, "item": item, "preset": preset,
                                         "inputs": inputs, "create_channels": create_channels,
                                         "force": force})


def pymeshop_channels(op=None, item=None, set=None, remove=None, sync=None):
    """Adds, changes or removes a Python Mesh Op's channels, as the bridge's
    pymeshop_channels does. One undo step."""
    return _bridge("pymeshop_channels", {"op": op, "item": item, "set": set,
                                         "remove": remove, "sync": sync})


def shader_layer_add(type, **settings):
    """Adds a Shader Tree layer of `type` with its settings (one undo
    step), as the bridge's shader_layer_add does; the answer's "layer" is
    its id."""
    return _bridge("shader_layer_add", dict(settings, type=type))


def shader_layer_set(layer, **settings):
    """Sets any Shader Tree layer's settings by id (one undo step)."""
    return _bridge("shader_layer_set", dict(settings, layer=layer))


def light_set(item=None, **values):
    """Sets light properties as the bridge's light_set does (one undo
    step); item_get(light) lists them with their units."""
    return _bridge("light_set", dict(values, item=item))


def camera_set(item=None, **values):
    """Sets camera properties as the bridge's camera_set does (one undo
    step), e.g. camera_set(cam, angle_of_view=1.0)."""
    return _bridge("camera_set", dict(values, item=item))


def backdrop_set(item=None, **values):
    """Sets Backdrop properties as the bridge's backdrop_set does."""
    return _bridge("backdrop_set", dict(values, item=item))


def environment_set(**values):
    """Sets the environment as the bridge's environment_set does; the
    answer's "environment" holds its id and values."""
    return _bridge("environment_set", values)


def subdivision_set(item=None, **values):
    """Subdivision levels and polygon kinds, as the bridge's
    subdivision_set does (one undo step)."""
    return _bridge("subdivision_set", dict(values, item=item))


def create_item(type, name=None, parent=None, position=None, rotation=None, scale=None):
    """Adds an item of `type` (a key from command_help item.create, e.g.
    "mesh", "locator", "camera", "light.area") and returns its id, as one
    undo step: named `name`, under `parent` (an item id; None: the scene
    root) and with its local position (m), rotation (radians, XYZ) and
    scale given as (x, y, z). The new item is selected, as Add Item
    leaves it."""
    before = _item_ids()
    with undo_group("Create Item"):
        run("item.create", type=type)
        new = [i for i in items() if i["id"] not in before]
        if not new:
            raise CommandError(f"item.create {type} made no item")
        chosen = [i for i in new if i.get("selected")] or new
        entry = max(chosen, key=lambda i: i["id"])
        item = entry["id"]
        if name is not None:
            run("item.name", name=name)
        if entry.get("parent") != parent:
            args = {"item": item, "keep_position": False}
            if parent is not None:
                args["parent"] = parent
            run("item.parent", **args)
        transform = {k: list(v) for k, v in (
            ("translation", position), ("rotation", rotation),
            ("scale", scale)) if v is not None}
        if transform:
            run("item.transform", item=item, **transform)
    return item


def anim_get(item):
    """An item's animation, as the scene file saves it:
    {"item", "joint", "transform", "pivot", "channels", "rig", "time"}.
    channels maps a channel name (pos.X ... scl.Z, or another animated
    channel) to {"curve": {"keys": [...]}, "rest"}; each key has a "time"
    in whole ticks and a "value" (angles in radians), plus its slopes when
    they aren't the default. rig lists the constraint pieces that drive
    the item. time gives the scene's "rate" ([num, den] frames per
    second), "start", "end", "current" and "ticks_per_second"."""
    ok, text = _operandi.anim_get(int(item))
    if not ok:
        raise CommandError(text)
    return _json.loads(text)


def anim_set(item, channels=None, remove_rig=None, transform=None, pivot=None):
    """Replaces whole channels of an item as one undo step and poses the
    scene at the current time: channels maps a channel name to
    {"curve", "rest"} in the shape anim_get gives, or None to remove that
    channel's keys. remove_rig lists ids of rig pieces (from anim_get's
    "rig") that drive this item, to remove with their settings. Keys must be in time order,
    one per time. transform and pivot replace the item's own values, in
    the shapes anim_get gives; animated channels still pose it."""
    data = {}
    if transform is not None:
        data["transform"] = transform
    if pivot is not None:
        data["pivot"] = pivot
    if channels is not None:
        data["channels"] = channels
    if remove_rig is not None:
        data["remove_rig"] = [int(i) for i in remove_rig]
    ok, text = _operandi.anim_set(int(item), _json.dumps(data))
    if not ok:
        raise CommandError(text)


def file_axes():
    """How Import turns a Y-up file into the scene (File Import's up axis
    preference): the three columns of the turn, each [x, y, z]."""
    ok, text = _operandi.file_axes()
    if not ok:
        raise CommandError(text)
    return _json.loads(text)


def file_items(path):
    """Every item a file would import, read without importing anything:
    {"items": [...], "notes": [...]}. Each item has the id, name, kind,
    parent and tags items() gives and the fields anim_get gives. The ids
    are the file's own and name no item in the scene."""
    ok, text = _operandi.file_items(str(path))
    if not ok:
        raise CommandError(text)
    return _json.loads(text)


def history():
    """The undo history: {"mark", "undo", "redo"}. undo lists the steps
    Edit > Undo would take back, oldest first, and redo the steps Edit >
    Redo would bring back, next first; each is {"label", "mark"}. mark
    goes up by one every time a step is recorded (undo and redo leave it
    alone), and a step's mark is the history's mark when it was recorded,
    so comparing marks tells whether anything was recorded since.
    A script's or kit command's steps become one when it ends; that step
    keeps the mark of the first of them."""
    ok, text = _operandi.history()
    if not ok:
        raise CommandError(text)
    return _json.loads(text)


def undo(steps=1):
    """Undoes the last step (or `steps` steps), as Edit > Undo does.
    Returns True; raises CommandError when there is nothing to undo."""
    for _ in range(steps):
        run("app.undo")
    return True


def redo(steps=1):
    """Redoes the last undone step (or `steps` steps), as Edit > Redo.
    Returns True; raises CommandError when there is nothing to redo."""
    for _ in range(steps):
        run("app.redo")
    return True


def set_time(frame):
    """Goes to a frame (not an undo step)."""
    run("operandi.time.set", frame=frame)


def set_channel(item, name, value):
    """Sets an item channel such as pos.Y, rot.X or scl.Z (one undo step;
    Auto Key keys it when on)."""
    run("transform.channel", name=name, value=value, item=item)


def set_key(item, *names):
    """Keys the named channels of item at the current time."""
    run("operandi.key.set", channels=",".join(f"{item}:{n}" for n in names))


# -- items and tags ----------------------------------------------------------

def items(tag=None, value=None):
    """Every item as a dict: id, name, kind, parent, visible, selected, tags. With
    tag, only items that have a tag of that type (with value, that value)."""
    args = {}
    if tag is not None:
        args["tag"] = tag
    if value is not None:
        args["value"] = value
    return query("operandi.item.list", **args)


def tag(item, kind):
    """The item's tag of type kind ("" when it has none), as the text
    stored: a JSON value comes back as its text, not decoded."""
    ok, text = _operandi.call(
        "query", _line("item.channel", {"item": item, "name": "tag:" + kind, "value": "?"}))
    if not ok:
        raise CommandError(text)
    return "" if text in (None, "null") else str(text)


def tags(item):
    """Every tag of the item as {type: value}: its key/value metadata (set
    with set_tag, found with items(tag=..., value=...))."""
    for entry in items():
        if entry.get("id") == item:
            return dict(entry.get("tags") or {})
    raise ValueError("no item %r" % (item,))


def set_tag(item, kind, value):
    """Sets the item's tag of type kind; "" removes it (one undo step)."""
    value = str(value)
    if value == "" and tag(item, kind) == "":
        return
    run("item.channel", item=item, name="tag:" + kind, value=value)


def scene_snapshot(geometry=None, time=None, lxo=False, transforms=False, matrices=None, maps=None, job=None):
    """The evaluated scene for a bridge to an outside renderer, as a dict:
    time, render size, render camera, every mesh (id, name, parent, visible,
    world, revision), materials by tag, lights, Replicators as scatters and
    the environment. Each light also carries what the render snapshot says
    about it: intensity_unit, dissolve, size, shape, falloff, shadow_color, visibility,
    light_group, links, a mesh light's mesh and use_mesh_transform, a dome
    light's radiance (keys a kind doesn't use are left out). geometry: mesh ids (or "all") whose points, polygons,
    tags, UVs and normals come too. maps: "all" or map names; each
    geometry mesh then also has "maps", its vertex maps in the mesh's order:
    name, kind ("uv", "weight", "color"), domain ("point" or "corner", in
    polygons order), values (None where a map has no value) and, for UV
    maps, selected. Maps it can't send are listed in "notes". time: seconds, the scene at that moment
    (the document doesn't move). lxo: True adds "lxo", the records an LXO
    import kept for kits (plug-in materials, node graphs and settings).
    matrices: which scatters carry their copies' world rows: None or "all"
    (every one), "none", or scatter ids. Every scatter has a count and a
    revision, so a bridge that polls asks for rows only when one changed.
    transforms: True answers only where things are (camera, lights, meshes'
    id, visible and world), cheap enough for every tick. job: a render
    job's id: the scene as it was when that frame started
    (render_job(folder).scene_snapshot() passes it)."""
    args = {} if job is None else {"job": str(job)}
    if transforms:
        return query("operandi.scene.snapshot", transforms=True, **args)

    if geometry is not None:
        if not isinstance(geometry, str):
            geometry = ",".join(str(int(g)) for g in geometry)
        args["geometry"] = geometry
    if maps is not None:
        if not isinstance(maps, str):
            maps = ",".join(str(m) for m in maps)
        args["maps"] = maps
    if time is not None:
        args["time"] = float(time)
    if lxo:
        args["lxo"] = True
    if matrices is not None:
        if not isinstance(matrices, str):
            matrices = ",".join(str(m) for m in matrices) or "none"
        args["matrices"] = matrices
    return query("operandi.scene.snapshot", **args)


def view_camera():
    """The active 3D view's eye, in the shape scene_snapshot() gives the
    render camera (world rows, horizontal fov, projection, ortho_width),
    with the view's aspect, size and name: for a bridge whose renderer
    follows the viewport. Only the app answers it."""
    return query("operandi.view.camera")


def views():
    """Every 3D view, as a list of dicts: view_camera()'s for that view,
    plus id, active and style (its Display button's text). Only the app
    answers it."""
    return query("operandi.view.list")


def pick(point=None, view=None):
    """What is under a point of a 3D view. point is (x, y) in the view,
    counted from its top left corner as view_camera()'s size is; without
    it, the pointer's last place over a view. view is an id from views()
    (default: the active view for a point, any view for the pointer).
    Returns None outside the views, else {"view", "x", "y", "origin",
    "direction", "hit"}: the world ray through the point, and None or the
    nearest polygon {"item", "face", "distance", "position"}. In Items
    mode face is None, because what is drawn there can differ from the
    mesh. Only the app answers it."""
    args = {}
    if point is not None:
        args["x"], args["y"] = float(point[0]), float(point[1])
    if view is not None:
        args["view"] = int(view)
    return query("operandi.view.pick", **args)


def snapping():
    """Snapping as a dict: on, targets {name: ticked} for the selection
    mode in use, inner_range and outer_range (screen pixels), and
    fixed_grid (its size in metres, or None). Only the app answers it."""
    return query("operandi.snapping.query")


def enabled(line):
    """Whether a command line can run now: {"enabled", "reason", "lit"}.
    reason says why it can't (what its greyed button's tooltip says) and
    lit is True when its button shows as on. An unknown command raises
    CommandError. Only the app answers it."""
    return query("operandi.command.state", line=str(line))


def pref(name):
    """A preference's value, by the name pref.value takes ("updates.channel";
    help pref.value lists them): True or False, a number, text or a list.
    Percentages are fractions, angles are radians and colors are "#rrggbb",
    as pref.value takes them. A kit's Preferences page is there too, while the
    kit is on: "kit.<kit id>.<key>". An unknown name raises CommandError. Only
    the app answers it."""
    return query("operandi.pref.query", name=str(name))


def layout():
    """The window's layout as a dict: name, and names (every layout, which
    run("layout.restore", name) shows). Only the app answers it."""
    return query("operandi.layout.query")


def shader_selection():
    """The rows selected in the Shader Tree, as a dict: layers (layer ids in
    the order they were clicked; material_get(layer=) reads one), render
    (the Render row), environment (None or {"item", "row", "layer"}, row
    being "item", "material" or "layer") and graph (a node graph's id, or
    None). Only the app answers it."""
    return query("operandi.shader.selection")


def node_selection():
    """The nodes selected in the Schematic panel used last, as a dict: level
    (what it shows, like "rig" or "material:12") and nodes (their keys, as
    query("operandi.graph.query") lists them). Selected wires aren't in it.
    Only the app answers it."""
    return query("operandi.graph.selection")


def item_groups():
    """The scene's item groups as a dict: picked (the id of the one picked in
    the Groups tab, or None) and groups, each {"id", "name", "members"}
    (item ids). Only the app answers it."""
    return query("operandi.itemGroup.query")


def paint():
    """The paint brush as a dict: tool (the one that is on, or None), command
    (what turns it on), tip (what operandi.paint.tip calls it) and settings,
    by the names operandi.paint.set takes: size in screen pixels, colors as
    [r, g, b], percentages as fractions. With no tool on they are the
    Airbrush's. Only the app answers it."""
    return query("operandi.paint.query")


def render_status():
    """Whether a final render runs, as a dict: rendering, path (the file it
    will write, or None), progress (None or {"samples_done",
    "samples_total", "paused"}) and last (None before the first render,
    {"error"} when the last one failed, else its path, width, height,
    samples, seconds and more). Open the file at last's path for the
    picture. Only the app answers it."""
    return query("operandi.render.status")


def _ask(kind, headless, **what):
    """Asks the person through the window: their answer, or headless() where
    there is no window."""
    ok, text = _operandi.call("ask", _json.dumps(dict(what, kind=kind)))
    if not ok:
        raise CommandError(text)
    return headless() if text is None else _json.loads(text)


_MESSAGE_KINDS = ("info", "warning", "error")


def message(text, title=None, kind="info"):
    """Shows text in a dialog and waits until it is closed. kind is "info",
    "warning" or "error"; without a title the dialog is named after the
    kind, or after the command or script for "info". Without a window
    (headless, or python_run over the MCP bridge) the text is printed."""
    if kind not in _MESSAGE_KINDS:
        raise ValueError(f"kind must be one of {', '.join(_MESSAGE_KINDS)}")
    text = str(text)
    _ask(
        "message",
        lambda: print(text),
        text=text,
        title=None if title is None else str(title),
        level=kind,
    )


def ask(text, buttons=("OK", "Cancel"), default=0, title=None):
    """Asks a question in a dialog; returns the index of the button
    pressed. Return presses the first button. Escape, or closing the
    dialog, presses the one named Cancel, else the last one. Without a
    window the answer is default."""
    if isinstance(buttons, str):
        raise ValueError("buttons must be a list of names")
    names = [str(b) for b in buttons]
    if not names or not all(n.strip() for n in names):
        raise ValueError("Give at least one button, each with a name")
    default = int(default)
    if not 0 <= default < len(names):
        raise ValueError(f"default must be 0 to {len(names) - 1}")
    return _ask(
        "ask",
        lambda: default,
        text=str(text),
        buttons=names,
        title=None if title is None else str(title),
    )


_FIELD_DEFAULTS = {
    "distance": 0.0,
    "angle": 0.0,
    "percent": 0.0,
    "number": 0.0,
    "count": 0,
    "choice": 0,
    "check": False,
    "text": "",
    "color": (0.8, 0.8, 0.8),
}
_FIELD_KEYS = {"key", "label", "kind", "default", "min", "max", "choices", "tooltip"}


def _ask_field(field):
    """One field of ask_values, checked and filled in."""
    f = dict(field)
    key = f.get("key")
    if not isinstance(key, str) or not key:
        raise ValueError("Each field needs a key")
    unknown = sorted(set(f) - _FIELD_KEYS)
    if unknown:
        raise ValueError(f"{key}: a field has no {', '.join(unknown)}")
    kind = f.setdefault("kind", "text")
    if kind not in _FIELD_DEFAULTS:
        raise ValueError(f"{key}: kind must be one of {', '.join(_FIELD_DEFAULTS)}")
    f["label"] = str(f.get("label") or key.replace("_", " ").title())
    default = f.get("default")
    default = _FIELD_DEFAULTS[kind] if default is None else default
    low, high = f.get("min"), f.get("max")
    if kind == "count" and low is None:
        low = 0
    if kind == "choice":
        f["choices"] = [str(c) for c in f.get("choices") or ()]
        default = int(default)
        if not 0 <= default < len(f["choices"]):
            raise ValueError(f"{key}: default must be the index of one of its choices")
    elif kind == "check":
        default = bool(default)
    elif kind == "text":
        default = str(default)
    elif kind == "color":
        default = [float(c) for c in default]
        if len(default) != 3:
            raise ValueError(f"{key}: a color is three numbers")
    else:
        default = int(default) if kind == "count" else float(default)
        if low is not None and high is not None and low > high:
            raise ValueError(f"{key}: min is above max")
        if (low is not None and default < low) or (high is not None and default > high):
            raise ValueError(f"{key}: default is outside min and max")
        f["min"], f["max"] = low, high
    f["default"] = default
    return f


def ask_values(title, fields):
    """Asks for values in a dialog; returns {key: value}, or None when it is
    canceled. fields is a list of dicts written like a kit panel's fields:
    key, label, kind (distance, angle, percent, number, count, choice,
    check, text or color), default, min and max for numbers, choices for a
    choice, and tooltip. Distances are metres, angles degrees, and a choice
    is the index of its name. The dialog opens with the values last
    accepted under the same title. Without a window the answer is the
    defaults. Use pick_file for a path."""
    title = str(title).strip()
    if not title:
        raise ValueError("Give the dialog a title")
    rows = [_ask_field(f) for f in fields]
    keys = [r["key"] for r in rows]
    if not rows or len(set(keys)) != len(keys):
        raise ValueError("Give at least one field, each with its own key")
    return _ask(
        "values",
        lambda: {r["key"]: r["default"] for r in rows},
        title=title,
        fields=rows,
    )


_PICK_MODES = ("open", "save", "folder")


def pick_file(mode="open", filters=(), start=None, multiple=False, title=None):
    """Shows the system's file panel; returns the chosen path, or None when
    it is canceled. mode is "open", "save" or "folder". filters are the
    file extensions offered (["exr", "png"]; none offers every file). start
    is the folder or file to begin at ("~/" is the home folder). With
    multiple, for "open", the answer is a list of paths. Without a window
    the answer is None."""
    if mode not in _PICK_MODES:
        raise ValueError(f"mode must be one of {', '.join(_PICK_MODES)}")
    if multiple and mode != "open":
        raise ValueError("multiple works only with mode 'open'")
    if isinstance(filters, str):
        filters = (filters,)
    return _ask(
        "file",
        lambda: None,
        mode=mode,
        filters=[str(f).removeprefix("*").removeprefix(".") for f in filters],
        start="" if start is None else str(start),
        multiple=bool(multiple),
        title=None if title is None else str(title),
    )


def status(text):
    """Shows text in the status line. It doesn't wait, and a finished
    script's own message replaces it. Without a window it is printed."""
    text = str(text)
    _ask("status", lambda: print(text), text=text)


class _Progress:
    """What progress() returns."""

    _ids = 0

    def __init__(self, title, total=None):
        _Progress._ids += 1
        self._id = _Progress._ids
        self._title = str(title)
        self._total = None if total is None else float(total)
        self._done = 0.0
        self._text = ""
        self._cancelled = False
        self._sent = 0.0
        self._quiet = False
        self._tell()

    def _tell(self, close=False):
        """Tells the window; a job with many small steps only does so ten
        times a second."""
        if self._quiet:
            return
        now = _time.monotonic()
        if not close and self._sent and now - self._sent < 0.1:
            return
        self._sent = now
        answer = _ask(
            "progress",
            lambda: None,
            id=self._id,
            title=self._title,
            total=self._total,
            done=self._done,
            text=self._text,
            close=close,
        )
        self._quiet = close or answer is None
        self._cancelled = self._cancelled or bool(answer)

    def step(self, text=None, by=1):
        self.set(self._done + by, text)

    def set(self, done, text=None):
        self._done = float(done)
        if text is not None:
            self._text = str(text)
        self._tell()

    @property
    def cancelled(self):
        self._tell()
        return self._cancelled

    def close(self):
        self._tell(close=True)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


def progress(title, total=None):
    """Shows a progress window with a Cancel button, for a job of a few
    seconds or more; it appears once the job has run for half a second. Use
    it as "with operandi.progress(...) as bar:"; the window goes away when
    the block ends, or with bar.close(). total is the number of steps;
    without it the bar only moves. bar.step(text) counts one more step (or
    by=), bar.set(done, text) says how many are done, and text shows under
    the bar. bar.cancelled becomes True after Cancel: raise
    operandi.Cancelled to undo what the job did, or finish normally to keep
    it. Without a window nothing shows and bar.cancelled stays False."""
    return _Progress(title, total)


def project_paths():
    """The active project, read-only, as a dict: name, root and folders
    (renders, cache, sourceimages, exports, ...) as full paths; None
    without a project. For a kit that saves renders or caches where the
    project keeps them. Only the app answers it."""
    return query("operandi.project.paths")


def scene_file():
    """Where the open scene is saved, read-only, as a dict: path and name
    (None before its first save) and modified (it has unsaved changes).
    For a kit that names what it writes after the scene. Only the app
    answers it."""
    return query("operandi.scene.file")

# -- volumes (docs/KITS.md, "Volumes") -----------------------------------------

def _volume_grids(grids):
    if not isinstance(grids, dict) or not grids:
        raise ValueError("grids is a dict of name -> float32 buffer")
    out = []
    for name, values in grids.items():
        kind = "float"
        if isinstance(values, tuple) and len(values) == 2 and values[0] == "vec3":
            kind, values = "vec3", values[1]
        out.append((str(name), kind, values))
    return out


def _volume_kit(kit):
    return kit or getattr(_kit_local, "kit", None)


def write_vdb(path, dims, origin, voxel_size, grids, cutoff=1e-3, serve=False, kit=None):
    """Writes grids as an OpenVDB file at path and gives the bytes written.

    dims is (nx, ny, nz) voxels, origin the corner of voxel (0, 0, 0) in
    metres, voxel_size the voxel's width. grids maps a name ("density",
    "temperature", "flame", "fuel", "vel", ...) to a float32 buffer (a
    numpy array, array('f'), bytes) of nx*ny*nz values, x fastest, then y,
    then z; a vec3 grid is ("vec3", buffer) with three values per voxel.
    Leaves with no voxel further than cutoff from 0 are left out.
    serve=True also does serve_volume(), so the viewport shows the voxels
    from memory instead of reading the file back.

    Inside a kit's own code (or with kit=) path must lie in one of the
    kit's [permissions] folders. Bad input raises ValueError, a path
    outside the folders PermissionError; nothing is written then. The file
    is written under a temporary name and renamed, so a VDB Volume showing
    it never reads half a file."""
    return _operandi.volume_write(
        str(path), tuple(int(d) for d in dims), tuple(float(o) for o in origin),
        float(voxel_size), _volume_grids(grids), float(cutoff), _volume_kit(kit),
        True, bool(serve))


def serve_volume(path, dims, origin, voxel_size, grids, cutoff=1e-3, kit=None):
    """Hands the viewport these voxels for path from memory, without
    writing the file: a VDB Volume showing path shows them at once. Same
    arguments and checks as write_vdb. Until the file is written, Cycles
    and export see the last written one. The voxels are kept until
    forget_volume(path), until path is served again or until the kit is
    turned off; a kit serves at most 64 paths, the oldest is forgotten
    first. Vec3 grids aren't served (the viewport doesn't draw them)."""
    _operandi.volume_write(
        str(path), tuple(int(d) for d in dims), tuple(float(o) for o in origin),
        float(voxel_size), _volume_grids(grids), float(cutoff), _volume_kit(kit),
        False, True)


def forget_volume(path, kit=None):
    """The viewport reads path from its file again. Only a path this kit
    (or, outside kits, a script) served is forgotten; gives whether it was."""
    return _operandi.volume_forget(str(path), _volume_kit(kit))


# -- kits (kit API 2, docs/KITS.md) ------------------------------------------

import collections as _collections
import importlib as _importlib
import itertools as _itertools
import os as _os
import sys as _sys
import struct as _struct
import threading as _threading
import time as _time
import traceback as _traceback

_kit_lock = _threading.Lock()
_kit_posted = {}     # kit id -> deque of functions waiting for their job
_kit_timers = {}     # kit id -> {timer id: Timer}
_kit_timer_ids = _itertools.count(1)
_kit_local = _threading.local()
# Each kit's on() subscriptions, touched only on Operandi's turn.
_kit_heard = {}
_kit_own = {}        # in a kit's own process: its id -> (module, _Kit)


class _Kit:
    """What a kit's start(kit) gets: its id, name and folders."""

    def __init__(self, id, name, folder, python_folder):
        self.id = id
        self.name = name
        self.folder = folder
        self.python_folder = python_folder

    @property
    def folders(self):
        """The kit's [permissions] folders on this computer ({cache}/...
        expanded), where write_vdb may write."""
        return list(_operandi.kit_folders(self.id))

    def __repr__(self):
        return "Kit({!r})".format(self.id)


def _current_kit(kit, call="post()"):
    kit = kit or getattr(_kit_local, "kit", None) or next(iter(_kit_own), None)
    if not kit:
        raise CommandError(f"{call} needs kit= outside a kit's own code")
    return kit


def post(fn, label="Kit", kit=None):
    """Runs fn() on Operandi's turn, as its own undo step named label.
    Any thread may post (a socket thread, a timer); fn itself may call
    everything in this module. Inside a kit's code kit= is known."""
    kit = _current_kit(kit)
    with _kit_lock:
        _kit_posted.setdefault(kit, _collections.deque()).append(fn)
    _operandi.kit_post(kit, label)


class RenderJob:
    """One frame Operandi asks a kit's renderer for ([[renderer]] with
    command). Reads the job folder the command was given; everything but
    scene_snapshot() may be called from any thread."""

    def __init__(self, folder):
        self.folder = str(folder)
        with open(_os.path.join(self.folder, "job.json"), encoding="utf-8") as f:
            self.data = _json.load(f)
        d, render = self.data, self.data["render"]
        self.id = d["id"]
        self.renderer = d["renderer"]
        self.frame, self.time = d["frame"], d["time"]
        self.width, self.height = render["width"], render["height"]
        self.samples = render["samples"]
        self.region = render["region"]
        self.outputs = list(render["outputs"])
        self.camera = d["camera"]
        self.settings = d["settings"]
        self.previews = d["previews"]
        self.scene_folder = d["scene"]
        self.output_folder = d["output"]
        self.ended = False

    def picture(self, output="combined"):
        """The path to write that output's picture to."""
        return _os.path.join(self.output_folder, str(output) + ".exr")

    def scene_snapshot(self, **args):
        """scene_snapshot() of the scene as it was when the frame started."""
        return scene_snapshot(job=self.id, **args)

    @property
    def cancelled(self):
        """True once the person cancels or finishes early, or the frame is
        over: write what there is, call done() and stop."""
        return (self.ended or not _os.path.isdir(self.output_folder)
                or _os.path.exists(_os.path.join(self.output_folder, ".cancel")))

    def _say(self, key, text):
        if not _report(self.folder, key, text):
            self.ended = True

    def progress(self, fraction):
        """How far the frame is, 0 to 1."""
        self._say("progress", float(fraction))

    def status(self, text):
        """The Render window's status."""
        self._say("status", text)

    def note(self, text):
        """Shown with the render's notes when it ends."""
        self._say("note", text)

    def partial(self, name):
        """A picture so far: the name of a file in the output folder."""
        self._say("partial", name)

    def _end(self, key, text):
        if not self.ended:
            self._say(key, text)
            self.ended = True
        _forget_render(self.folder)

    def done(self):
        """The pictures are written."""
        self._end("done", "")

    def fail(self, why):
        """The frame can't be rendered."""
        self._end("failed", why)


class LiveSession:
    """A live picture a kit's renderer draws ([[renderer]] with
    live_command): the Preview window's or a 3D view's. Reads the session folder the
    command was given. Use one from one thread of yours."""

    _HEAD, _SLOT_HEAD, _SLOTS = 4096, 64, 2

    def __init__(self, folder):
        self.folder = str(folder)
        with open(_os.path.join(self.folder, "session.json"), encoding="utf-8") as f:
            self.data = _json.load(f)
        self.kit, self.renderer = self.data["kit"], self.data["renderer"]
        self.view = None       # the newest view order
        self.scene = 0         # the newest scene order's seq
        self.settings = {}
        self.paused = False
        self._over = False
        self._orders, self._read, self._half = 1, 0, b""
        self._files, self._capacity, self._slot, self._sequence = 0, 0, 0, 0

    @property
    def ended(self):
        """True once the picture is closed, or the session failed: stop."""
        return self._over or not _os.path.isdir(self.folder)

    def orders(self, wait=0.0):
        """What Operandi said since the last call, oldest first, as dicts;
        view, scene, settings and paused follow. Waits up to `wait` seconds
        for something to come."""
        until = _time.monotonic() + wait
        while True:
            found = self._new_orders()
            if found or self.ended or _time.monotonic() >= until:
                return found
            _time.sleep(0.005)

    def _new_orders(self):
        found, more = [], True
        while more:
            more = False
            path = _os.path.join(self.folder, "orders-{}.jsonl".format(self._orders))
            try:
                with open(path, "rb") as f:
                    f.seek(self._read)
                    new = f.read()
            except OSError:
                break
            self._read += len(new)
            *lines, self._half = (self._half + new).split(b"\n")
            for line in lines:
                order = _json.loads(line)
                cmd = order["cmd"]
                if cmd == "more":
                    self._orders, self._read, self._half, more = self._orders + 1, 0, b"", True
                    break
                if cmd == "view":
                    self.view = order
                elif cmd in ("scene", "update"):
                    self.scene = order["seq"]
                    self.settings = order.get("settings", self.settings)
                elif cmd in ("pause", "resume"):
                    self.paused = cmd == "pause"
                elif cmd == "quit":
                    self.done()
                found.append(order)
        return found

    def scene_snapshot(self, **args):
        """scene_snapshot() of the scene to draw, the newest sent. From a
        thread it waits for Operandi's turn."""
        args["job"] = self.data["id"]
        if getattr(_kit_local, "kit", None):
            return scene_snapshot(**args)
        answer, ready = [], _threading.Event()

        def read():
            try:
                answer.append((scene_snapshot(**args), None))
            except BaseException as e:
                answer.append((None, e))
            ready.set()

        post(read, "Read the scene", kit=self.kit)
        while not ready.wait(0.2):
            if self.ended:
                raise CommandError("the live session is over")
        found, error = answer[0]
        if error is not None:
            raise error
        return found

    def show(self, width, height, rgba, depth=None, finished=False):
        """Shows a picture of the newest view and scene orders() gave.
        rgba: bytes, 8-bit sRGB, alpha premultiplied, top row first. depth:
        32-bit floats, meters along the view; without it a 3D view goes by
        Operandi's own surfaces. finished: nothing better comes until
        something changes."""
        n = width * height
        rgba = memoryview(rgba).cast("B")
        depth = b"" if depth is None else memoryview(depth).cast("B")
        if n == 0 or len(rgba) != n * 4 or len(depth) not in (0, n * 4):
            raise ValueError("a {} x {} picture needs {} bytes".format(width, height, n * 4))
        if self.ended or self.view is None:
            return
        try:
            self._write_frame(width, height, rgba, depth, finished)
        except OSError:
            if not self.ended:
                raise

    def _write_frame(self, width, height, rgba, depth, finished):
        pack = _struct.pack
        size = len(rgba) * 2
        path = _os.path.join(self.folder, "frames-{}.bin".format(self._files))
        if size > self._capacity:
            self._files, self._capacity = self._files + 1, size
            path = _os.path.join(self.folder, "frames-{}.bin".format(self._files))
            head = bytearray(self._HEAD)
            _struct.pack_into("<8sIIQ", head, 0, b"OPHYLIV1", 1, self._SLOTS, size)
            for k in range(self._SLOTS):
                _struct.pack_into("<Q", head, 64 + self._SLOT_HEAD * k, self._HEAD + size * k)
            with open(path, "wb") as f:
                f.write(head)
                f.truncate(self._HEAD + size * self._SLOTS)
            _report(self.folder, "frames", path)
        self._slot = (self._slot + 1) % self._SLOTS
        at = 32 + self._SLOT_HEAD * self._slot
        with open(path, "r+b", buffering=0) as f:
            # An odd number says that the slot is being written.
            f.seek(at)
            f.write(pack("<Q", self._sequence + 1))
            f.seek(self._HEAD + self._capacity * self._slot)
            for part in (rgba, depth):
                while part:
                    part = part[f.write(part):]
            f.seek(at + 8)
            f.write(pack("<IIQQ", width, height, self.view["seq"], self.scene))
            f.seek(at + 40)
            f.write(pack("<II", bool(finished), not depth))
            self._sequence += 2
            f.seek(at)
            f.write(pack("<Q", self._sequence))
        self._say("frame", "{} {}".format(self._slot, self._sequence))

    def show_file(self, name, finished=False, view=None, scene=None):
        """Shows a picture your renderer saved in the session folder: an
        EXR (linear) or 8-bit PNG file's name. view and scene: the seq of
        the orders it shows, the newest unless given."""
        view = self.view["seq"] if view is None and self.view else view or 0
        self._say("picture", "{} {} {} {}".format(
            int(view), int(self.scene if scene is None else scene), int(bool(finished)), name))

    def applied(self, seq):
        """The snapshot folder of that order has been read."""
        self._say("applied", int(seq))

    def status(self, text):
        """What the renderer is doing, until its first picture."""
        self._say("status", text)

    def note(self, text):
        """Something the renderer can't draw."""
        self._say("note", text)

    def done(self):
        """Drawing has stopped."""
        self._end("done", "")

    def fail(self, why):
        """Drawing can't go on; the person sees why."""
        self._end("failed", why)

    def _say(self, key, text):
        if not self._over and not _report(self.folder, key, text):
            self._over = True

    def _end(self, key, text):
        self._say(key, text)
        self._over = True
        _forget_render(self.folder)


# Kit id -> the folders of its frames and live sessions that still go.
_kit_renders = {}


def _report(folder, key, text):
    """Adds a line to a frame's or live session's report. False when it is
    over and its folder gone."""
    # One write per line, so lines from two threads never mix.
    line = "{}: {}\n".format(key, " ".join(str(text).split()))
    try:
        with open(_os.path.join(folder, "report.txt"), "a", encoding="utf-8") as f:
            f.write(line)
    except OSError:
        return False
    return True


def _forget_render(folder):
    with _kit_lock:
        for folders in _kit_renders.values():
            folders.discard(folder)


def render_job(folder):
    """The frame a kit's render command was asked for: its job argument."""
    return RenderJob(folder)


def live_session(folder):
    """The live picture a kit's live command was asked for: its session
    argument."""
    return LiveSession(folder)


def _kit_render(kit, name, **arg):
    """Runs a renderer's command. It only starts the frame or the live
    session, so an error here ends it: nothing else would."""
    folder, = arg.values()
    if not _os.path.isdir(folder):
        return  # Closed or cancelled before its turn came.
    with _kit_lock:
        _kit_renders.setdefault(kit, set()).add(folder)
    try:
        _as_kit(kit, _kit_function(kit, name), **arg)
    except BaseException as e:
        text = str(e) if isinstance(e, CommandError) else "{}: {}".format(type(e).__name__, e)
        _report(folder, "failed", text)
        _forget_render(folder)
        raise


class _Timer:
    """every(): calls fn every `seconds` on Operandi's turn until stop()."""

    # A tick that waits this long (or 10 intervals, if longer) was lost:
    # its job never ran, and the timer would wait for it forever (Leo,
    # 2026-12-10: Octane stopped following until he reconnected). It is
    # handed over again. A tick that was only slow runs once all the same.
    LOST_AFTER = 5.0

    def __init__(self, kit, seconds, fn, label):
        self.kit, self.seconds, self.fn, self.label = kit, seconds, fn, label
        self._stop = _threading.Event()
        self._id = next(_kit_timer_ids)
        self._sequence = 0
        self._waiting_since = None
        self._thread = _threading.Thread(
            target=self._loop, name="operandi-kit-timer", daemon=True)

    def _loop(self):
        while not self._stop.wait(self.seconds):
            try:
                self._post_due(_time.monotonic())
            except Exception:
                pass  # one failed post mustn't end the timer

    def _post_due(self, now):
        with _kit_lock:
            if self._stop.is_set():
                return
            since = self._waiting_since
            if since is None:
                self._sequence += 1
            elif now - since < max(self.LOST_AFTER, 10 * self.seconds):
                return
            # An expired job retries the same tick. Never let it claim
            # another callback or a later tick from this timer.
            self._waiting_since = now
            ticket = (self._id, self._sequence)
        _operandi.kit_post(self.kit, self.label, ticket)

    def _tick(self, sequence):
        with _kit_lock:
            if (self._stop.is_set() or self._waiting_since is None
                    or sequence != self._sequence):
                return
            self._waiting_since = None
        _as_kit(self.kit, self.fn)

    def stop(self):
        self._stop.set()
        with _kit_lock:
            timers = _kit_timers.get(self.kit)
            if timers is not None:
                timers.pop(self._id, None)
                if not timers:
                    _kit_timers.pop(self.kit)


def every(seconds, fn, label="Kit", kit=None):
    """Calls fn() every `seconds` (at least 0.05) on Operandi's turn, each
    call its own undo step named label. Returns a Timer; a kit's timers
    stop when it is turned off."""
    kit = _current_kit(kit)
    t = _Timer(kit, max(0.05, float(seconds)), fn, label)
    with _kit_lock:
        _kit_timers.setdefault(kit, {})[t._id] = t
    t._thread.start()
    return t


_CHANGE_KINDS = (
    "action_center_changed", "channel_selection_changed", "falloff_changed",
    "history_changed", "item_added", "item_changed", "item_groups_changed",
    "item_removed", "layout_changed", "material_changed", "mode_changed",
    "node_selection_changed", "paint_changed", "playback",
    "preferences_changed", "render_finished", "render_settings_changed",
    "render_started",
    "scene_loaded", "scene_saved", "selection_changed", "settings_changed",
    "shader_selection_changed", "snapping_changed", "symmetry_changed",
    "time_changed", "tool_changed", "tool_values", "vertex_maps_changed",
    "view_changed", "work_plane_changed")


class _Subscription:
    """What on() returns: close() ends it."""

    def __init__(self, kit, kind, fn, items, what):
        self.kit, self.kind, self._fn = kit, kind, fn
        self._items = None if items is None else {int(i) for i in items}
        self._what = None if what is None else (
            {what} if isinstance(what, str) else set(what))

    def close(self):
        """Stops calling the function. Closing twice does no harm."""
        if self in _kit_heard.get(self.kit, []):
            _kit_heard[self.kit].remove(self)
            _listen(self.kit)

    def _wanted(self, event):
        """event as this one asked for it, or None."""
        if event["kind"] == "resync":
            return event
        if event["kind"] != self.kind:
            return None
        if "items" not in event:
            return event
        items = event["items"]
        if self.kind == "item_changed":
            items = [i for i in items
                     if (self._items is None or i["id"] in self._items)
                     and (self._what is None or self._what & set(i["what"]))]
        elif self._items is not None:
            items = [i for i in items if i in self._items]
        return dict(event, items=items) if items else None


def _listen(kit):
    kinds = sorted({s.kind for s in _kit_heard.get(kit, [])})
    ok, answer = _operandi.call("listen", _json.dumps([kit, kinds]))
    if not ok:
        raise CommandError(answer)


def on(kind, fn, items=None, what=None, kit=None):
    """Calls fn(event) after something changed, on Operandi's turn; the
    answer's close() ends it, and so does turning the kit off. kind and
    what event (a dict) carries besides "kind" and "cause":
    "item_added" and "item_removed": items [id, ...]. "item_changed":
    items [{"id", "what"}, ...], what being some of "name", "visibility",
    "transform" (its own, not its parent's), "hierarchy" (its parent),
    "mesh", "keys" (its animation) and "channels" (any other setting).
    "selection_changed": nothing; ask selection(). "mode_changed": mode and
    was. "material_changed": layers (Shader Tree layer ids) and materials
    (tags). "tool_changed": tool and was, as tool() names them, or None.
    "tool_values": tool and values. "time_changed": frame. "playback":
    playing. "scene_loaded" (opened, new, or another tab) and
    "scene_saved": path. "render_started": path. "render_finished": path,
    error (None when it worked) and seconds. "settings_changed": keys, of
    this kit's own settings. "render_settings_changed" (the Render item):
    renderer, the one picked now; what, any of "renderer" (another was
    picked), "settings" (a kit renderer's own) and "shared" (any other
    row); and settings, the keys that changed by renderer id. Read a
    value with query("operandi.render.rendererSetting", key=...).
    These carry nothing but the cause; ask the function named for what is
    there now: "action_center_changed" (action_center(); the mode, not the
    centre moving), "work_plane_changed", "symmetry_changed",
    "snapping_changed", "falloff_changed" (the falloffs themselves),
    "vertex_maps_changed", "view_changed" (views()), "layout_changed",
    "preferences_changed" (pref()), "paint_changed", "item_groups_changed",
    "shader_selection_changed", "node_selection_changed",
    "channel_selection_changed" (query("operandi.anim.query")) and
    "history_changed" (history()). They wait for a drag to end.
    cause is "edit", "undo", "redo", "load", "time", or "kit:<id>" for a
    kit's own job, so a kit can pass over what it did itself.
    With items= (a list of ids) and what= (a word or a list) fn hears only
    about those. Several changes in a row can come as one. An event of kind
    "resync" means too many were waiting: read again what you need. fn can
    only read; to edit, it calls post()."""
    if kind not in _CHANGE_KINDS:
        raise ValueError("{!r} isn't a kind of change; they are: {}".format(
            kind, ", ".join(_CHANGE_KINDS)))
    if not callable(fn):
        raise TypeError("Give on() a function to call")
    kit = _current_kit(kit, "on()")
    sub = _Subscription(kit, kind, fn, items, what)
    _kit_heard.setdefault(kit, []).append(sub)
    try:
        _listen(kit)
    except Exception:
        _kit_heard[kit].remove(sub)
        raise
    return sub


def _kit_changes(kit):
    """Hands a kit the changes waiting for it. One function that fails
    doesn't keep the others from hearing; the first error is reported."""
    ok, answer = _operandi.call("changes", kit)
    if not ok:
        raise CommandError(answer)
    failed = None
    for event in _json.loads(answer):
        for sub in list(_kit_heard.get(kit, [])):
            mine = sub._wanted(event)
            # An earlier function may have closed this one.
            if mine is None or sub not in _kit_heard.get(kit, []):
                continue
            try:
                _as_kit(kit, sub._fn, dict(mine))
            except Exception as e:
                if failed is None:
                    failed = e
                else:
                    _traceback.print_exc()
    if failed is not None:
        raise failed


_session_settings = {}


class settings:
    """What a kit remembers between sessions. operandi.settings.get(key,
    default=None) gives a value back, set(key, value) keeps one, remove(key)
    forgets it and all() gives every one as a dict. Values are what JSON
    holds: numbers, text, True, False, None, lists and dicts. Each kit has
    its own, kept in a plain text file, so don't keep passwords there.
    A row of the kit's Preferences page ([[setting]] in kit.toml) is one of
    them: get() gives its default until it is changed, and set() refuses a
    value that doesn't fit it. Inside a kit's code kit= is known; a script gives it. Run without the
    app, they last only until Python ends."""

    @staticmethod
    def _call(call, text):
        ok, answer = _operandi.call(call, text)
        if not ok:
            raise CommandError(answer)
        return None if answer is None else _json.loads(answer)

    @staticmethod
    def all(kit=None):
        kit = _current_kit(kit, "settings")
        kept = settings._call("settings", kit)
        if kept is None:
            kept = _json.loads(_json.dumps(_session_settings.get(kit, {})))
        return kept

    @staticmethod
    def get(key, default=None, kit=None):
        return settings.all(kit).get(str(key), default)

    @staticmethod
    def set(key, value, kit=None):
        kit, key = _current_kit(kit, "settings"), str(key)
        if not key:
            raise ValueError("Give the setting a name")
        text = _json.dumps([kit, key, [value]], allow_nan=False)
        if settings._call("settings_set", text) is None:
            _session_settings.setdefault(kit, {})[key] = _json.loads(text)[2][0]

    @staticmethod
    def remove(key, kit=None):
        kit, key = _current_kit(kit, "settings"), str(key)
        if settings._call("settings_set", _json.dumps([kit, key, []])) is None:
            _session_settings.get(kit, {}).pop(key, None)


class scene_data:
    """What a kit keeps in the scene. operandi.scene_data.get(key,
    default=None) gives a value back, set(key, value) keeps one, remove(key)
    forgets it and all() gives every one as a dict. Values are what JSON
    holds: numbers, text, True, False, None, lists and dicts. They are saved
    with the scene and undone with it, and stay in it when the kit is off or
    not installed. Each kit has its own; inside a kit's code kit= is known,
    a script gives it. For what belongs to the person and not to one scene,
    use operandi.settings."""

    @staticmethod
    def all(kit=None):
        return settings._call("scene_data", _current_kit(kit, "scene_data"))

    @staticmethod
    def get(key, default=None, kit=None):
        return scene_data.all(kit).get(str(key), default)

    @staticmethod
    def set(key, value, kit=None):
        kit = _current_kit(kit, "scene_data")
        settings._call("scene_data_set", _json.dumps(
            [kit, str(key), [value]], allow_nan=False))

    @staticmethod
    def remove(key, kit=None):
        kit = _current_kit(kit, "scene_data")
        settings._call("scene_data_set", _json.dumps([kit, str(key), []]))


def _panel(panel):
    """A panel's full id: "<kit>.<panel>", or a bare panel id inside a
    kit's own code."""
    panel = str(panel)
    if "." not in panel:
        kit = getattr(_kit_local, "kit", None)
        if kit:
            panel = kit + "." + panel
    return panel


def panel_set(panel, key, value):
    """Sets a value of a kit's panel ([[panel]] in kit.toml); key "status"
    sets its status line ("Connected"). panel is "<kit>.<panel>", or just
    the panel's id inside the kit's own code."""
    if isinstance(value, bool):
        value = "true" if value else "false"
    run("operandi.kit.panelSet", panel=_panel(panel), key=key, value=str(value))


def panel_choices(panel, key, names):
    """Gives choice value key of a kit's panel the names in the list names
    (a renderer's passes, a colour config's views); the chosen one stays
    when it is still there."""
    run("operandi.kit.panelSet", panel=_panel(panel), key=str(key) + ".choices",
        value=_json.dumps([str(n) for n in names]))


def renderer_choices(key, choices, renderer=None):
    """Gives the setting key of a kit's renderer new choices while the kit
    runs (a colour config's views); the setting says choices_change = true.
    choices is a list of values, or of {"value": ..., "label": ...} dicts,
    and holds the setting's default. The scene keeps its value. renderer is
    "<kit>.<renderer>", or just its name inside the kit's own code; without
    it, the scene's renderer."""
    args = {} if renderer is None else {"renderer": _panel(renderer)}
    run("operandi.render.rendererChoices", key=key,
        choices=_json.dumps(list(choices)), **args)


def panel_hide(panel, keys):
    """Shows every value of a kit's panel but the ones in the list keys
    (a renderer's settings of another kernel); hidden values keep their
    values. An empty list shows them all."""
    run("operandi.kit.panelSet", panel=_panel(panel), key=".hidden",
        value=_json.dumps([str(k) for k in keys]))


def panel_get(panel, key=None):
    """A value of a kit's panel (a number, True/False, a choice's index or
    text); "status" is its status line. Without key, every value as a dict."""
    if key is None:
        return query("operandi.kit.panelGet", panel=_panel(panel))
    return query("operandi.kit.panelGet", panel=_panel(panel), key=key)


def command_state(command, enabled=None, reason=None, lit=None, kit=None):
    """Greys or lights every button and menu entry of a kit's own command.
    enabled=False greys it, with reason as its tooltip, and it can't run
    until enabled=True; lit=True shows it as on. What you leave out stays
    as it is. command is "<kit>.<command>", or just the command's name
    inside the kit's own code. Call it when something changes: Operandi
    remembers it until the kit stops. Without a window it does nothing."""
    if reason is not None and enabled is not False:
        raise ValueError("reason goes with enabled=False")
    change = {
        "command": str(command),
        "enabled": None if enabled is None else bool(enabled),
        "reason": None if reason is None else str(reason),
        "lit": None if lit is None else bool(lit),
    }
    kit = kit or getattr(_kit_local, "kit", None) or next(iter(_kit_own), None)
    ok, text = _operandi.call("command_state", _json.dumps([kit, change]))
    if not ok:
        raise CommandError(text)


def _kit_adopt(kit, name, folder, python_folder, mod):
    """This process is the kit's own and mod its entry file."""
    _kit_own[kit] = (mod, _Kit(kit, name, folder, python_folder))


def _kit_find(kit):
    return _kit_own[kit][0] if kit in _kit_own else _sys.modules.get(kit)


def _kit_module(kit):
    mod = _kit_find(kit)
    if mod is None:
        raise CommandError("Kit {} isn't running".format(kit))
    return mod


def _as_kit(kit, call, *args, **kw):
    # A kit's function can run another kit's command that answers.
    outer = getattr(_kit_local, "kit", None)
    _kit_local.kit = kit
    try:
        return call(*args, **kw)
    finally:
        _kit_local.kit = outer


def _forget_submodules(mod):
    """reload() runs only the package itself again: without this a kit
    updated while Operandi runs kept its other modules' old code (#2875)."""
    for name in [n for n in _sys.modules if n.startswith(mod.__name__ + ".")]:
        old = _sys.modules.pop(name)
        # `from . import part` takes the package's attribute if it has one
        parent, _, part = name.rpartition(".")
        if parent == mod.__name__ and getattr(mod, part, None) is old:
            delattr(mod, part)


def _kit_start(kit, name, folder, python_folder):
    if python_folder not in _sys.path:
        _sys.path.insert(0, python_folder)
    mod = _sys.modules.get(kit)
    if mod:
        _forget_submodules(mod)
        _importlib.invalidate_caches()
    mod = _importlib.reload(mod) if mod else _importlib.import_module(kit)
    start = getattr(mod, "start", None)
    if start is not None:
        _as_kit(kit, start, _Kit(kit, name, folder, python_folder))


def _kit_start_own(kit):
    mod, info = _kit_own[kit]
    _as_kit(kit, mod.start, info)


def _kit_stop(kit):
    with _kit_lock:
        timers = _kit_timers.pop(kit, {})
        _kit_posted.pop(kit, None)
        renders = _kit_renders.pop(kit, ())
    for folder in renders:
        _report(folder, "failed", "its kit was turned off or reloaded")
    _kit_heard.pop(kit, None)
    for t in timers.values():
        t.stop()
    mod = _kit_find(kit)
    stop = getattr(mod, "stop", None) if mod else None
    if stop is not None:
        _as_kit(kit, stop)


def _kit_function(kit, name):
    fn = getattr(_kit_module(kit), name, None)
    if fn is None:
        raise CommandError("Kit {} has no function {}".format(kit, name))
    return fn


def _kit_command(kit, name, args_json):
    _as_kit(kit, _kit_function(kit, name), **_json.loads(args_json))


def _plain(kit, name, value):
    """value as JSON text: an answer is plain data, whoever asked."""
    try:
        return _json.dumps(value, allow_nan=False)
    except (TypeError, ValueError) as e:
        raise CommandError(
            "{}.{} answers with something that isn't plain data (text, "
            "numbers, True/False, None, lists, dicts): {}".format(kit, name, e)) from e


def _kit_command_answer(kit, name, args_json):
    value = _as_kit(kit, _kit_function(kit, name), **_json.loads(args_json))
    _operandi.kit_answer(_plain(kit, name, value))


@_contextlib.contextmanager
def _only_answers(kit, name, whole):
    """Operandi refuses every change the block tries."""
    start = {"command": "{}.{}".format(kit, name), "whole": whole}
    _operandi.call("query_begin", _json.dumps(start))
    try:
        yield
    finally:
        _operandi.call("query_end", "")


def _kit_command_query(kit, name, args_json):
    with _only_answers(kit, name, True):
        _kit_command_answer(kit, name, args_json)


def _kit_answer(kit, command, args, query):
    """Runs a kit command that answers inside the running script."""
    fn = _kit_function(kit, command)
    guard = _only_answers(kit, command, False) if query else _contextlib.nullcontext()
    try:
        with guard:
            value = _as_kit(kit, fn, **args)
    except CommandError:
        raise
    except Exception as e:
        raise CommandError("{}.{}: {}: {}".format(
            kit, command, type(e).__name__, e)) from e
    return _json.loads(_plain(kit, command, value))


def _kit_run_next(kit):
    with _kit_lock:
        queue = _kit_posted.get(kit)
        fn = queue.popleft() if queue else None
    if fn is not None:
        _as_kit(kit, fn)


def _kit_run_timer(kit, timer_id, sequence):
    with _kit_lock:
        timer = _kit_timers.get(kit, {}).get(timer_id)
    if timer is not None:
        timer._tick(sequence)
