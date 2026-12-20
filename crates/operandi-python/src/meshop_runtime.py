"""Operandi's Python Mesh Op runtime (operandi-core meshop_python.rs).

A script defines run(mesh, channels). This module checks it (syntax and
sandbox rules, without running it) and runs it in a restricted namespace:
no file, process or network access, builtins without the escape hatches,
imports only from an allow list. It is not a security boundary against a
determined attacker -- nothing in-process in CPython is -- but it stops
the realistic cases (a model reaching for open() or os.path, a scene that
quietly writes files). The trust gate in Operandi decides which scripts
run at all.

The sandbox's design -- an explicit namespace, restricted builtins, a
guarded __import__ with an allow list, static refusal of dunder attribute
access -- and its module and builtin lists follow pyMop's sandbox.py
(Python Mesh Operator for Modo, version 2.7.2), rewritten here for
Operandi without any of its Modo API:

    MIT License

    Copyright (c) 2020 ShawnFrueh

    Permission is hereby granted, free of charge, to any person obtaining
    a copy of this software and associated documentation files (the
    "Software"), to deal in the Software without restriction, including
    without limitation the rights to use, copy, modify, merge, publish,
    distribute, sublicense, and/or sell copies of the Software, and to
    permit persons to whom the Software is furnished to do so, subject to
    the following conditions:

    The above copyright notice and this permission notice shall be
    included in all copies or substantial portions of the Software.

    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
    EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
    MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
    NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
    LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
    OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION
    WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

The rest is Operandi's (GPL-3.0-or-later).
"""
import ast
import builtins as _builtins
import json as _json
import math as _math
import traceback as _traceback

SCRIPT_FILE = "<python mesh op>"

# --------------------------------------------------------------------------
#  The allow list
# --------------------------------------------------------------------------
ALLOWED_MODULES = {
    "array", "bisect", "cmath", "collections", "colorsys", "copy",
    "dataclasses", "decimal", "enum", "fractions", "functools", "heapq",
    "itertools", "json", "math", "numbers", "operator", "random", "re",
    "statistics", "string", "struct", "typing",
    # numeric libraries, when this Python has them
    "numpy",
}
REMOVED_BUILTINS = {
    "breakpoint", "compile", "delattr", "eval", "exec", "exit", "getattr",
    "globals", "help", "input", "locals", "memoryview", "open", "quit",
    "setattr", "vars",
}
MAX_PRINTED = 20000


class SandboxError(ImportError):
    """A script tried to leave the sandbox."""


def _allowed(name):
    return name.split(".")[0] in ALLOWED_MODULES


def _guarded_import(name, globals_=None, locals_=None, fromlist=(), level=0):
    if level:
        raise SandboxError("relative imports aren't available in a mesh op")
    if not _allowed(name):
        raise SandboxError(
            "import %r isn't available in a mesh op (sandbox). Allowed: %s"
            % (name, ", ".join(sorted(ALLOWED_MODULES))))
    return _builtins.__import__(name, globals_, locals_, fromlist, level)


def _safe_builtins(printer):
    src = _builtins.__dict__
    out = {k: v for k, v in src.items()
           if k not in REMOVED_BUILTINS and not k.startswith("_")}
    out["__import__"] = _guarded_import
    # class statements need it; it reaches nothing outside.
    out["__build_class__"] = src["__build_class__"]
    out["__name__"] = "operandi_meshop"
    out["print"] = printer
    return out


# --------------------------------------------------------------------------
#  The mesh a script gets and returns
# --------------------------------------------------------------------------
class Mesh(object):
    """Points, polygons and what hangs on them.

    points: list of (x, y, z) in metres (item space, Y up).
    polygons: list of point index lists; a polygon's front is the side
        its points run anticlockwise round.
    materials: one material tag per polygon.
    parts: one part name (or None) per polygon.
    kinds: one kind per polygon: "face", "subdiv", "catmull_clark",
        "patch", "line", "curve", "bspline", "bezier" (lines and curves
        also "closed_line" ...).
    weights: {map: {point: weight}}; colors: {map: {point: (r, g, b, a)}};
    morphs: {map: {point: (dx, dy, dz)}}: vertex maps, sparse.
    uvs: {map: [per polygon: [(u, v) per corner] or None]}.
    creases: {(a, b): weight}: edge weights (subdivision creases), a < b.
    rotations: {point: (x, y, z)}: per-point rotation (XYZ angles in
        radians) a Replicator gives the copy on that point.
    scales: {point: (x, y, z)}: per-point scale for the Replicator.
    selected: the polygons the op's Selection picked, or None (all).
    falloff: the op's falloff weight per point, or None (no falloff).
    """

    __slots__ = ("points", "polygons", "materials", "parts", "kinds", "weights",
                 "colors", "morphs", "uvs", "creases", "rotations", "scales",
                 "selected", "falloff", "name", "item")

    def __init__(self, points=None, polygons=None, materials=None):
        self.points = list(points) if points is not None else []
        self.polygons = [list(p) for p in polygons] if polygons is not None else []
        n = len(self.polygons)
        self.materials = list(materials) if materials is not None else [""] * n
        self.parts = [None] * n
        self.kinds = ["face"] * n
        self.weights = {}
        self.colors = {}
        self.morphs = {}
        self.uvs = {}
        self.creases = {}
        self.rotations = {}
        self.scales = {}
        self.selected = None
        self.falloff = None
        self.name = ""
        self.item = 0

    def add_point(self, x, y=None, z=None):
        """Adds a point, (x, y, z) or x, y, z; returns its index."""
        if y is None and z is None:
            x, y, z = x
        self.points.append((float(x), float(y), float(z)))
        return len(self.points) - 1

    def add_polygon(self, points, material=None, kind="face", part=None):
        """Adds a polygon through these point indices; returns its index.
        material: its tag (default the first polygon's, or Default);
        kind: "face", "subdiv", "line", "curve" ...; part: a part name."""
        self.polygons.append([int(i) for i in points])
        self.materials.append(material or "")
        self.kinds.append(kind)
        self.parts.append(part)
        return len(self.polygons) - 1

    def copy(self):
        m = Mesh(self.points, self.polygons, self.materials)
        m.parts = list(self.parts)
        m.kinds = list(self.kinds)
        m.weights = {k: dict(v) for k, v in self.weights.items()}
        m.colors = {k: dict(v) for k, v in self.colors.items()}
        m.morphs = {k: dict(v) for k, v in self.morphs.items()}
        m.uvs = {k: [None if c is None else list(c) for c in v] for k, v in self.uvs.items()}
        m.creases = dict(self.creases)
        m.rotations = dict(self.rotations)
        m.scales = dict(self.scales)
        m.name = self.name
        m.item = self.item
        return m

    def selection(self):
        """The selected polygons, or every polygon when nothing is picked."""
        if self.selected is None:
            return list(range(len(self.polygons)))
        return list(self.selected)

    def polygon_center(self, index):
        """The average of a polygon's points."""
        poly = self.polygons[index]
        n = float(len(poly))
        sx = sy = sz = 0.0
        for i in poly:
            x, y, z = self.points[i]
            sx += x
            sy += y
            sz += z
        return (sx / n, sy / n, sz / n)

    def polygon_normal(self, index):
        """A polygon's unit normal (Newell's method); (0, 0, 0) for a
        degenerate one or a line."""
        poly = self.polygons[index]
        nx = ny = nz = 0.0
        for a, b in zip(poly, poly[1:] + poly[:1]):
            x0, y0, z0 = self.points[a]
            x1, y1, z1 = self.points[b]
            nx += (y0 - y1) * (z0 + z1)
            ny += (z0 - z1) * (x0 + x1)
            nz += (x0 - x1) * (y0 + y1)
        length = _math.sqrt(nx * nx + ny * ny + nz * nz)
        if length == 0.0:
            return (0.0, 0.0, 0.0)
        return (nx / length, ny / length, nz / length)

    def point_normals(self):
        """A unit normal per point: the average of its polygons' normals."""
        acc = [[0.0, 0.0, 0.0] for _ in self.points]
        for i, poly in enumerate(self.polygons):
            n = self.polygon_normal(i)
            for p in poly:
                a = acc[p]
                a[0] += n[0]
                a[1] += n[1]
                a[2] += n[2]
        out = []
        for x, y, z in acc:
            length = _math.sqrt(x * x + y * y + z * z)
            out.append((x / length, y / length, z / length) if length else (0.0, 1.0, 0.0))
        return out

    def lines(self):
        """The point lists of the line and curve polygons, in order (a
        closed one repeats its first point at the end)."""
        out = []
        for poly, kind in zip(self.polygons, self.kinds):
            if kind.endswith(("line", "curve", "bspline", "bezier")):
                pts = [self.points[i] for i in poly]
                if kind.startswith("closed_") and pts:
                    pts.append(pts[0])
                out.append(pts)
        return out

    def __repr__(self):
        return "Mesh(%d points, %d polygons)" % (len(self.points), len(self.polygons))


def _mesh_from(points, polygons, materials, extra):
    """A Mesh with what operandi-core's meshop_python_data.rs sends."""
    m = Mesh(points, polygons, materials)
    n = len(m.polygons)
    m.parts = list(extra.get("parts") or [None] * n)
    m.kinds = list(extra.get("kinds") or ["face"] * n)
    m.weights = {k: {int(p): w for p, w in v.items()} for k, v in (extra.get("weights") or {}).items()}
    m.colors = {k: {int(p): tuple(c) for p, c in v.items()} for k, v in (extra.get("colors") or {}).items()}
    m.morphs = {k: {int(p): tuple(d) for p, d in v.items()} for k, v in (extra.get("morphs") or {}).items()}
    m.uvs = {k: [None if c is None else [None if uv is None else tuple(uv) for uv in c] for c in v]
             for k, v in (extra.get("uvs") or {}).items()}
    m.creases = {(int(a), int(b)): w for a, b, w in (extra.get("creases") or [])}
    m.rotations = {int(p): tuple(r) for p, r in (extra.get("rotations") or {}).items()}
    m.scales = {int(p): tuple(r) for p, r in (extra.get("scales") or {}).items()}
    m.selected = extra.get("selected")
    m.falloff = extra.get("falloff")
    return m


def _extra_of(m, n):
    """What goes back to Operandi besides points, polygons, materials."""
    def pad(values, fill):
        values = list(values)[:n]
        return values + [fill] * (n - len(values))

    def num(x):
        return float(x)

    out = {
        "parts": [None if p in (None, "") else str(p) for p in pad(m.parts, None)],
        "kinds": [str(k) for k in pad(m.kinds, "face")],
        "weights": {str(k): {str(int(p)): num(w) for p, w in v.items()} for k, v in m.weights.items()},
        "colors": {str(k): {str(int(p)): [num(c) for c in col] for p, col in v.items()}
                   for k, v in m.colors.items()},
        "morphs": {str(k): {str(int(p)): [num(c) for c in d] for p, d in v.items()}
                   for k, v in m.morphs.items()},
        "uvs": {str(k): [None if c is None else [None if uv is None else [num(uv[0]), num(uv[1])] for uv in c]
                         for c in pad(v, None)]
                for k, v in m.uvs.items()},
        "creases": [[min(int(a), int(b)), max(int(a), int(b)), num(w)] for (a, b), w in m.creases.items()],
        "rotations": {str(int(p)): [num(c) for c in r] for p, r in m.rotations.items()},
        "scales": {str(int(p)): [num(c) for c in r] for p, r in m.scales.items()},
    }
    return _json.dumps(out)


class Channels(dict):
    """The op's user channels: name -> value (vectors as (x, y, z))."""

    def __missing__(self, name):
        raise KeyError(
            "no channel %r: add it in the op's Properties, or declare it in the "
            "script's '# channels:' header (have: %s)"
            % (name, ", ".join(sorted(self)) or "none"))


# --------------------------------------------------------------------------
#  Checking without running
# --------------------------------------------------------------------------
def _issue(severity, line, message):
    return (severity, line or 0, message)


def check(code):
    """(issues, channels_used): issues are (severity, line, message) with
    severity 'error' or 'warning'; line 0 = the whole script."""
    issues = []
    used = []
    try:
        tree = ast.parse(code, SCRIPT_FILE)
    except SyntaxError as e:
        return ([_issue("error", e.lineno, "syntax error: %s" % e.msg)], [])
    for node in ast.walk(tree):
        line = getattr(node, "lineno", 0)
        if isinstance(node, ast.Import):
            for alias in node.names:
                if not _allowed(alias.name):
                    issues.append(_issue("error", line,
                        "import %r isn't available in a mesh op (allowed: %s)"
                        % (alias.name, ", ".join(sorted(ALLOWED_MODULES)))))
        elif isinstance(node, ast.ImportFrom):
            if node.level:
                issues.append(_issue("error", line, "relative imports aren't available"))
            elif not _allowed(node.module or ""):
                issues.append(_issue("error", line,
                    "import from %r isn't available in a mesh op (allowed: %s)"
                    % (node.module, ", ".join(sorted(ALLOWED_MODULES)))))
        elif isinstance(node, ast.Attribute):
            if node.attr.startswith("__"):
                issues.append(_issue("error", line,
                    "%r: names with double underscores aren't available in a mesh op"
                    % node.attr))
        elif isinstance(node, ast.Name):
            if node.id in REMOVED_BUILTINS:
                issues.append(_issue("error", line,
                    "%s() isn't available in a mesh op (sandbox)" % node.id))
            elif node.id.startswith("__") and node.id != "__name__":
                issues.append(_issue("error", line,
                    "%r: names with double underscores aren't available in a mesh op"
                    % node.id))
        elif isinstance(node, ast.Constant) and isinstance(node.value, str):
            # str.format templates that reach into attributes ("{0.__class__}").
            text = node.value
            if "{" in text and (".__" in text or "[__" in text):
                issues.append(_issue("error", line,
                    "format templates can't reach double-underscore names in a mesh op"))
        elif isinstance(node, ast.Subscript):
            # channels["name"]
            if isinstance(node.value, ast.Name) and node.value.id == "channels":
                key = node.slice
                if isinstance(key, ast.Constant) and isinstance(key.value, str):
                    used.append(key.value)
        elif isinstance(node, ast.Call):
            # channels.get("name", ...)
            f = node.func
            if (isinstance(f, ast.Attribute) and f.attr == "get"
                    and isinstance(f.value, ast.Name) and f.value.id == "channels"
                    and node.args and isinstance(node.args[0], ast.Constant)
                    and isinstance(node.args[0].value, str)):
                used.append(node.args[0].value)
    run_defs = [n for n in tree.body
                if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef)) and n.name == "run"]
    if not run_defs:
        issues.append(_issue("error", 0,
            "the script defines no run(mesh, channels) function at its top level"))
    else:
        f = run_defs[-1]
        if isinstance(f, ast.AsyncFunctionDef):
            issues.append(_issue("error", f.lineno, "run can't be async"))
        a = f.args
        positional = len(a.posonlyargs) + len(a.args)
        required = positional - len(a.defaults)
        if a.vararg is None and positional < 2:
            issues.append(_issue("error", f.lineno,
                "run takes two arguments: run(mesh, channels)"))
        elif required > 2:
            issues.append(_issue("error", f.lineno,
                "run needs more than two arguments; it is called as run(mesh, channels)"))
    seen = set()
    used = [n for n in used if not (n in seen or seen.add(n))]
    return (issues, used)


# --------------------------------------------------------------------------
#  Running
# --------------------------------------------------------------------------
def _script_traceback(exc, code):
    """The exception with only the script's own frames, each with its line."""
    lines = code.splitlines()
    frames = [f for f in _traceback.extract_tb(exc.__traceback__)
              if f.filename == SCRIPT_FILE]
    out = []
    if frames:
        out.append("Traceback (most recent call last):\n")
        for f in frames:
            out.append('  File "%s", line %d, in %s\n' % (SCRIPT_FILE, f.lineno, f.name))
            if f.lineno and 0 < f.lineno <= len(lines):
                out.append("    %s\n" % lines[f.lineno - 1].strip())
    out.extend(_traceback.format_exception_only(type(exc), exc))
    return "".join(out)


def _point(p, n):
    try:
        x, y, z = p
        return (float(x), float(y), float(z))
    except Exception:
        raise TypeError("point %d isn't (x, y, z): %r" % (n, p))


def _result_mesh(result, given):
    if result is None:
        result = given
    if isinstance(result, dict):
        result = Mesh(result.get("points"), result.get("polygons"), result.get("materials"))
    elif isinstance(result, tuple) and len(result) in (2, 3):
        result = Mesh(*result)
    if not isinstance(result, Mesh):
        raise TypeError(
            "run must return a Mesh (or None to keep the mesh it was given), not %s"
            % type(result).__name__)
    points = [_point(p, n) for n, p in enumerate(result.points)]
    polygons = []
    for n, poly in enumerate(result.polygons):
        try:
            polygons.append([int(i) for i in poly])
        except Exception:
            raise TypeError("polygon %d isn't a list of point indices: %r" % (n, poly))
        if any(i < 0 for i in polygons[-1]):
            raise ValueError("polygon %d has a negative point index" % n)
    materials = [str(m) if m else "" for m in result.materials]
    materials += [""] * (len(polygons) - len(materials))
    return points, polygons, materials[:len(polygons)], _extra_of(result, len(polygons))


def run(code, points, polygons, materials, channels_json, scene_time, extra_json):
    """Runs code's run(mesh, channels). Returns (ok, points, polygons,
    materials, extra_json, printed, error)."""
    printed = []
    size = [0]

    def printer(*args, sep=" ", end="\n", file=None, flush=False):
        text = sep.join(str(a) for a in args) + end
        if size[0] < MAX_PRINTED:
            printed.append(text)
            size[0] += len(text)

    try:
        issues, _used = check(code)
        errors = [i for i in issues if i[0] == "error"]
        if errors:
            text = "".join(
                ("line %d: %s\n" % (line, msg)) if line else (msg + "\n")
                for _s, line, msg in errors)
            return (False, None, None, None, None, "", text)
        extra = _json.loads(extra_json) or {}
        inputs = []
        for i in extra.get("inputs") or []:
            # Parts, kinds, UVs and maps come too (selected / falloff don't).
            m = _mesh_from(i["points"], i["polygons"], i["materials"], i)
            m.name = i.get("name", "")
            m.item = i.get("item", 0)
            inputs.append(m)
        namespace = {
            "__builtins__": _safe_builtins(printer),
            "__name__": "operandi_meshop",
            "Mesh": Mesh,
            "math": _math,
            "scene_time": float(scene_time),
            "inputs": inputs,
        }
        exec(compile(code, SCRIPT_FILE, "exec"), namespace)
        mesh = _mesh_from(points, polygons, materials, extra)
        channels = Channels(_json.loads(channels_json))
        for k, v in list(channels.items()):
            if isinstance(v, list):
                channels[k] = tuple(v)
        result = namespace["run"](mesh, channels)
        pts, polys, mats, extra_out = _result_mesh(result, mesh)
        return (True, pts, polys, mats, extra_out, "".join(printed), None)
    except KeyboardInterrupt:
        return (False, None, None, None, None, "".join(printed),
                "the script ran too long and was stopped")
    except BaseException as e:  # noqa: B902 - a script's SystemExit is its error too
        return (False, None, None, None, None, "".join(printed), _script_traceback(e, code))
