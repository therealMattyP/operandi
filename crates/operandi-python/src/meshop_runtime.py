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
from itertools import chain as _chain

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
    # A copy: the builtins dict is shared by every interpreter thread, and
    # another script adding a name mid-loop raised "dictionary changed
    # size during iteration" (flaky meshop preset test under load).
    src = dict(_builtins.__dict__)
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
    members: {point: index}: which of a Replicator's variants (or its
        prototype group's members) the copy on that point shows, 0 = the
        first; points without one pick at random.
    selected: the polygons the op's Selection picked, or None (all).
    falloff: the op's falloff weight per point, or None (no falloff).
    """

    __slots__ = ("points", "polygons", "materials", "parts", "kinds", "weights",
                 "colors", "morphs", "uvs", "creases", "rotations", "scales",
                 "members", "selected", "falloff", "name", "item", "particles")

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
        self.members = {}
        self.selected = None
        self.falloff = None
        self.name = ""
        self.item = 0
        self.particles = Particles({})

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
        m.members = dict(self.members)
        m.name = self.name
        m.item = self.item
        m.particles = self.particles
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
    m.members = {int(p): int(i) for p, i in (extra.get("members") or {}).items()}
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
        "members": {str(int(p)): int(i) for p, i in m.members.items()},
    }
    return _json.dumps(out)


class Particle(dict):
    """One particle: "position" (also "pos"), "velocity", "id", "size",
    "scale", "rotation" (XYZ angles), "orientation" (quaternion x, y, z,
    w), "matrix" (its three axes, scaled, as rows) and every value the
    source carries by name ("age", a weight map ...)."""

    __slots__ = ()

    @property
    def matrix(self):
        return self["matrix"]


def _axes(q, scale):
    """The rows of the rotation matrix of quaternion q (x, y, z, w), each
    axis times its scale."""
    x, y, z, w = q
    rows = ((1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w)),
            (2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)),
            (2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)))
    return tuple(tuple(c * k for c in r) for r, k in zip(rows, scale))


class Particles(object):
    """The particles of one input, in this item's space: a sequence of
    Particle dicts, and the columns as lists (positions, velocities, ids,
    sizes, scales, rotations, orientations, values = {name: [...]}).
    simulated is True for a physics Particles item."""

    __slots__ = ("positions", "velocities", "ids", "sizes", "scales", "rotations",
                 "orientations", "values", "simulated", "name", "item", "_list")

    def __init__(self, columns, name="", item=0):
        def col(key, size):
            return [tuple(v) if size else v for v in columns.get(key) or []]
        self.positions = col("position", 3)
        self.velocities = col("velocity", 3)
        self.ids = col("id", 0)
        self.sizes = col("size", 0)
        self.scales = col("scale", 3)
        self.rotations = col("rotation", 3)
        self.orientations = col("orientation", 4)
        self.values = {k: list(v) for k, v in (columns.get("values") or {}).items()}
        self.simulated = bool(columns.get("simulated"))
        self.name = name
        self.item = item
        self._list = None

    def __len__(self):
        return len(self.positions)

    def __repr__(self):
        return "<%d particles of %r>" % (len(self), self.name)

    def _particles(self):
        if self._list is None:
            out = []
            for i, p in enumerate(self.positions):
                q = self.orientations[i] if i < len(self.orientations) else (0.0, 0.0, 0.0, 1.0)
                k = self.scales[i] if i < len(self.scales) else (1.0, 1.0, 1.0)
                one = Particle(
                    position=p, pos=p,
                    velocity=self.velocities[i] if i < len(self.velocities) else (0.0, 0.0, 0.0),
                    id=self.ids[i] if i < len(self.ids) else i,
                    size=self.sizes[i] if i < len(self.sizes) else 1.0,
                    scale=k, orientation=q,
                    rotation=self.rotations[i] if i < len(self.rotations) else (0.0, 0.0, 0.0),
                    matrix=_axes(q, k))
                for name, v in self.values.items():
                    if i < len(v):
                        one.setdefault(name, v[i])
                out.append(one)
            self._list = out
        return self._list

    def __iter__(self):
        return iter(self._particles())

    def __getitem__(self, i):
        return self._particles()[i]


class Gradient(object):
    """A gradient channel: keys (input, output, shape) the script samples
    with gradient(x) (or gradient.value(x)). Before the first key and
    after the last it holds the end value. Sampled exactly as Operandi's
    gradients are (operandi-core materials/gradient.rs, Curve::sample)."""

    __slots__ = ("keys",)

    def __init__(self, keys):
        self.keys = [(float(k["at"]), float(k["out"]), str(k.get("shape", "Smooth")))
                     for k in keys]

    def __repr__(self):
        return "Gradient(%r)" % ([(a, o) for a, o, _s in self.keys],)

    def __call__(self, x):
        return self.value(x)

    def value(self, x):
        keys = self.keys
        if not keys:
            return 0.0
        x = float(x)
        if x <= keys[0][0] or len(keys) == 1:
            return keys[0][1]
        if x >= keys[-1][0]:
            return keys[-1][1]
        i = 0
        while i + 1 < len(keys) and keys[i + 1][0] <= x:
            i += 1
        (a_at, a_out, shape), (b_at, b_out, _b) = keys[i], keys[i + 1]
        w = b_at - a_at
        if w <= 0.0:
            return b_out
        t = (x - a_at) / w
        if shape == "Stepped":
            return a_out
        if shape == "Linear":
            return a_out + (b_out - a_out) * t

        def slope(j):
            if j == 0 or j + 1 >= len(keys):
                return 0.0
            dx = keys[j + 1][0] - keys[j - 1][0]
            return 0.0 if dx <= 0.0 else (keys[j + 1][1] - keys[j - 1][1]) / dx

        h00 = 2.0 * t ** 3 - 3.0 * t * t + 1.0
        h10 = t ** 3 - 2.0 * t * t + t
        h01 = -2.0 * t ** 3 + 3.0 * t * t
        h11 = t ** 3 - t * t
        v = h00 * a_out + h10 * w * slope(i) + h01 * b_out + h11 * w * slope(i + 1)
        return min(max(v, min(a_out, b_out)), max(a_out, b_out))


def _channel_value(v):
    """A channel's value as a script reads it: vectors as tuples, a
    gradient's keys as a Gradient."""
    if isinstance(v, list):
        if v and isinstance(v[0], dict):
            return Gradient(v)
        return tuple(v)
    return v


class Channels(dict):
    """The op's user channels: name -> value (vectors as (x, y, z))."""

    def __missing__(self, name):
        raise KeyError(
            "no channel %r: add it in the op's Properties, or declare it in the "
            "script's '# channels:' header (have: %s)"
            % (name, ", ".join(sorted(self)) or "none"))


# --------------------------------------------------------------------------
#  History: the scene at earlier times (meshop_python_history.rs)
# --------------------------------------------------------------------------
def _rows(cols):
    """A 4x4 matrix as 4 rows from 16 numbers in column order."""
    return tuple(tuple(float(cols[c * 4 + r]) for c in range(4)) for r in range(4))


def _matmul(a, b):
    return tuple(tuple(sum(a[r][k] * b[k][c] for k in range(4)) for c in range(4))
                 for r in range(4))


def _inverse(m):
    """The inverse of an affine 4x4 matrix (rows); identity when it has none."""
    a, b, c = m[0][:3], m[1][:3], m[2][:3]
    det = (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
           + a[2] * (b[0] * c[1] - b[1] * c[0]))
    if det == 0.0 or det != det:
        return _rows([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1])
    inv = [[(b[1] * c[2] - b[2] * c[1]) / det, (a[2] * c[1] - a[1] * c[2]) / det,
            (a[1] * b[2] - a[2] * b[1]) / det],
           [(b[2] * c[0] - b[0] * c[2]) / det, (a[0] * c[2] - a[2] * c[0]) / det,
            (a[2] * b[0] - a[0] * b[2]) / det],
           [(b[0] * c[1] - b[1] * c[0]) / det, (a[1] * c[0] - a[0] * c[1]) / det,
            (a[0] * b[1] - a[1] * b[0]) / det]]
    t = (m[0][3], m[1][3], m[2][3])
    out = []
    for r in range(3):
        out.append((inv[r][0], inv[r][1], inv[r][2],
                    -(inv[r][0] * t[0] + inv[r][1] * t[1] + inv[r][2] * t[2])))
    out.append((0.0, 0.0, 0.0, 1.0))
    return tuple(out)


class Pose(object):
    """Where an item was at one time.

    matrix: its world matrix, 4 rows of 4 numbers (column vectors: the
        position is the last column).
    position: its world position (x, y, z).
    """

    __slots__ = ("matrix",)

    def __init__(self, matrix):
        self.matrix = matrix

    @property
    def position(self):
        m = self.matrix
        return (m[0][3], m[1][3], m[2][3])

    def transform(self, p):
        """Point p from the item's space into world space."""
        m = self.matrix
        x, y, z = p
        return tuple(m[r][0] * x + m[r][1] * y + m[r][2] * z + m[r][3] for r in range(3))

    def inverse_transform(self, p):
        """World point p in the item's space."""
        return Pose(_inverse(self.matrix)).transform(p)

    def local(self, other):
        """This pose seen from other (a Pose or a 4x4 matrix): other's
        inverse times this matrix."""
        m = other.matrix if isinstance(other, Pose) else tuple(tuple(r) for r in other)
        return Pose(_matmul(_inverse(m), self.matrix))

    def __repr__(self):
        return "Pose(position=(%.4g, %.4g, %.4g))" % self.position


class History(object):
    """The scene at every frame of the window before now, oldest first.

    times: the times in seconds, one frame apart; the last is scene_time.
    fps: frames a second. seconds: how far back the header asked for.
    self: this item's Pose at each time.
    history["name"]: a watched item's Poses, or a watched channel's
        values, one per time.
    """

    __slots__ = ("times", "fps", "seconds", "self", "_watch")

    def __init__(self, data):
        self.times = [float(t) for t in data.get("times") or []]
        self.fps = float(data.get("fps") or 0.0)
        self.seconds = float(data.get("seconds") or 0.0)
        self.self = [Pose(_rows(m)) for m in data.get("self") or []]
        self._watch = {}
        for name, w in (data.get("watch") or {}).items():
            if w.get("kind") == "item":
                self._watch[name] = [Pose(_rows(m)) for m in w.get("matrices") or []]
            else:
                self._watch[name] = [float(v) for v in w.get("values") or []]

    def __getitem__(self, name):
        if name == "self":
            return self.self
        try:
            return self._watch[name]
        except KeyError:
            raise KeyError("nothing watched as %r: add it under '# watch:' (have: %s)"
                           % (name, ", ".join(sorted(self._watch)) or "none"))

    def __contains__(self, name):
        return name == "self" or name in self._watch

    def names(self):
        """The watched names (self is always there too)."""
        return sorted(self._watch)

    def velocity(self, name="self"):
        """How fast a watched item moves now (world (x, y, z) a second),
        or a watched channel changes (units a second), from the last two
        frames; zero with one frame."""
        values = self[name]
        if len(values) < 2 or self.fps <= 0.0:
            return 0.0 if values and not isinstance(values[0], Pose) else (0.0, 0.0, 0.0)
        a, b = values[-2], values[-1]
        if isinstance(a, Pose):
            pa, pb = a.position, b.position
            return tuple((pb[i] - pa[i]) * self.fps for i in range(3))
        return (b - a) * self.fps

    def __repr__(self):
        return "History(%d frames, watching %s)" % (
            len(self.times), ", ".join(self.names()) or "nothing")


# --------------------------------------------------------------------------
#  State between frames
# --------------------------------------------------------------------------
# The snapshots themselves are kept by the engine (meshop.rs, a
# FrameStore from operandi-core frame_state.rs): it hands run() the
# snapshot the frame before left, or None, and keeps the state run()
# hands back with its estimated size. Here: copying and measuring.
class StateError(TypeError):
    """state holds something it can't keep."""


def _is_array(v):
    t = type(v)
    return t.__module__ == "numpy" and t.__name__ == "ndarray"


_SCALARS = frozenset((float, int, bool, str, type(None)))
_NUMBERS = frozenset((float, int, bool, type(None)))


def _flat_kind(v):
    """For a list or tuple: "scalars" when it holds only numbers, text,
    True/False and None, "tuples" when it holds only tuples of those,
    else None. Type sets are built in C, so this is quick for 50k points."""
    types = set(map(type, v))
    if types <= _SCALARS:
        return "scalars"
    if types == {tuple} and set(map(type, _chain.from_iterable(v))) <= _SCALARS:
        return "tuples"
    return None


def _copy_state(v):
    """A copy of state value v deep enough that the script editing it
    leaves the snapshot alone: dicts and lists are copied, immutable
    values shared, numpy arrays copied."""
    t = type(v)
    if t in _SCALARS:
        return v
    if t is list:
        if _flat_kind(v):
            return list(v)
        return [_copy_state(x) for x in v]
    if t is dict:
        return {k: _copy_state(x) for k, x in v.items()}
    if t is tuple:
        return v if _flat_kind(v) else tuple(_copy_state(x) for x in v)
    if _is_array(v):
        return v.copy()
    return v


def _state_bytes(v, where):
    """Roughly how much memory v takes, refusing what state can't keep."""
    t = type(v)
    if t in _NUMBERS:
        return 32
    if t is str:
        return 56 + len(v)
    if t is list or t is tuple:
        kind = _flat_kind(v)
        if kind == "scalars":
            return 64 + 40 * len(v)
        if kind == "tuples":
            return 64 + 8 * len(v) + sum(map(len, v)) * 40 + 48 * len(v)
        size = 64 + 8 * len(v)
        for i, x in enumerate(v):
            size += _state_bytes(x, "%s[%d]" % (where, i))
        return size
    if t is dict:
        size = 64
        for k, x in v.items():
            if type(k) not in (str, int, float, bool, tuple):
                raise StateError("%s: a key of %s can't be kept in state" % (where, type(k).__name__))
            size += 100 + _state_bytes(x, "%s[%r]" % (where, k))
        return size
    if _is_array(v):
        if v.dtype.kind == "O":
            raise StateError("%s: a numpy array of objects can't be kept in state" % where)
        return 112 + int(v.nbytes)
    raise StateError(
        "%s holds a %s; state keeps numbers, text, True/False, None, lists, tuples, "
        "dicts and numpy arrays" % (where, t.__name__))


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


def run(code, points, polygons, materials, channels_json, scene_time, extra_json,
        state_start=None):
    """Runs code's run(mesh, channels). state_start is the snapshot the
    frame before left (None: start over). Returns (ok, points, polygons,
    materials, extra_json, printed, error, state, state_bytes); state is
    None unless the op keeps state."""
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
            return (False, None, None, None, None, "", text, None, 0)
        extra = _json.loads(extra_json) or {}
        inputs = []
        for i in extra.get("inputs") or []:
            # Parts, kinds, UVs and maps come too (selected / falloff don't).
            m = _mesh_from(i["points"], i["polygons"], i["materials"], i)
            m.name = i.get("name", "")
            m.item = i.get("item", 0)
            m.particles = Particles(i.get("particles") or {}, m.name, m.item)
            inputs.append(m)
        # The inputs that are point sources: Particles items, and meshes
        # that are only points (a point cloud for a Replicator).
        particles = [m.particles for m in inputs
                     if m.particles.simulated or (m.points and not m.polygons)]
        history = extra.get("history")
        state_info = extra.get("state")
        if state_info and state_start is not None:
            state, state_reset = _copy_state(state_start), False
        else:
            state, state_reset = {}, True
        namespace = {
            "__builtins__": _safe_builtins(printer),
            "__name__": "operandi_meshop",
            "Mesh": Mesh,
            "Pose": Pose,
            "math": _math,
            "scene_time": float(scene_time),
            "inputs": inputs,
            "particles": particles,
            # pyMop's name for the same list, so its scripts port.
            "particle_list": particles,
            "history": History(history) if history else None,
            "state": state,
            "state_reset": state_reset,
        }
        exec(compile(code, SCRIPT_FILE, "exec"), namespace)
        mesh = _mesh_from(points, polygons, materials, extra)
        channels = Channels(_json.loads(channels_json))
        for k, v in list(channels.items()):
            channels[k] = _channel_value(v)
        result = namespace["run"](mesh, channels)
        pts, polys, mats, extra_out = _result_mesh(result, mesh)
        kept, kept_bytes = None, 0
        if state_info:
            # The global, so a script may also rebind it (state = {...}).
            kept = namespace.get("state")
            if not isinstance(kept, dict):
                raise StateError("state must stay a dict, not %s" % type(kept).__name__)
            kept_bytes = _state_bytes(kept, "state")
        return (True, pts, polys, mats, extra_out, "".join(printed), None, kept, kept_bytes)
    except KeyboardInterrupt:
        return (False, None, None, None, None, "".join(printed),
                "the script ran too long and was stopped", None, 0)
    except BaseException as e:  # noqa: B902 - a script's SystemExit is its error too
        return (False, None, None, None, None, "".join(printed), _script_traceback(e, code),
                None, 0)
