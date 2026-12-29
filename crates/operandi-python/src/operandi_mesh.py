# SPDX-License-Identifier: MIT
# Copyright (c) 2026 the Operandi contributors. Part of the kit SDK; see
# LICENSE-SDK at the repository root.
"""Whole meshes for kits: `operandi.Mesh`.

A mesh arrives as one packet of bytes and every attribute here is a view of
its part of it, so reading one map of a big mesh costs that map alone. An
attribute a kit doesn't touch goes back as "leave it as it is", without its
data. Works with plain Python; with NumPy, numpy.asarray(mesh.points) is an
array straight on the packet.

The packet's layout is operandi-kit-api/src/mesh_packet.rs; the names below
are its constants.
"""

import json as _json
import struct as _struct
from array import array as _array
from collections.abc import Mapping as _Mapping
from collections.abc import MutableMapping as _MutableMapping
from collections.abc import MutableSequence as _MutableSequence

_MAGIC = b"OPDIMESH"
_MAJOR, _MINOR = 1, 1
_HEADER = _struct.Struct("<8sIIIIQQQIIQ")
_ENTRY = _struct.Struct("<IIIIIIIIQQQQ")
_NONE = 0xFFFFFFFF
_MAIN = 0

_STRING_ENDS, _STRING_BYTES = 1, 2
_POSITIONS, _FACE_OFFSETS, _CORNER_POINTS = 10, 11, 12
_FACE_MATERIAL, _FACE_PART, _FACE_KIND, _FACE_FLAGS = 13, 14, 15, 16
_MAP_UV, _MAP_WEIGHT, _MAP_COLOR, _MAP_MORPH = 20, 21, 22, 23
_ROTATIONS, _SCALES, _MEMBERS = 30, 31, 32
_CREASE_EDGES, _CREASE_WEIGHTS = 40, 41
_SELECTED, _FALLOFF, _MIRROR_POINTS = 50, 51, 52
_SOURCE_POINTS, _SOURCE_POLYGONS = 60, 61
_ITEM_ID, _ITEM_WORLD = 70, 71

_ANY, _POINT, _POLYGON, _CORNER, _EDGE = 0, 1, 2, 3, 4
_KEEP, _RGBA, _ABSOLUTE, _CURRENT = 1, 2, 4, 8
_SMOOTH, _SAME_ENDS = 1, 8
_UNSAID = 255
_DOMAIN_NAMES = {_POINT: "point", _POLYGON: "polygon", _EDGE: "edge"}
_ELEMENT_DOMAINS = {name: domain for domain, name in _DOMAIN_NAMES.items()}

# The number types: the packet's code by array typecode, and back.
_CODES = {"B": 1, "I": 2, "Q": 3, "d": 4}
_TYPECODES = {code: typecode for typecode, code in _CODES.items()}
_DTYPES = {"B": "<u1", "I": "<u4", "Q": "<u8", "d": "<f8"}

_KINDS = ("face", "subdiv", "catmull_clark", "patch",
          "line", "closed_line", "curve", "closed_curve",
          "bspline", "closed_bspline", "bezier", "closed_bezier")
_KIND_CODES = {name: code for code, name in enumerate(_KINDS)}
# The other spellings mesh_get and mesh_set use.
_KIND_CODES.update(subdivision=1, catmullClark=2, polyline=4,
                   closed_polyline=5)


def _is_array(value):
    """A NumPy array or anything that converts like one."""
    return hasattr(value, "astype") and hasattr(value, "shape")


def _copied(numbers, code):
    """A flat buffer of numbers as an array of its own."""
    if memoryview(numbers).format != code:
        return _array(code, numbers)
    out = _array(code)
    if len(numbers):
        # An empty view can't be cast.
        out.frombytes(memoryview(numbers).cast("B"))
    return out


def _flat(value, code, width, what):
    """`value`, rows of `width` numbers in any shape a kit may have them, as
    one array."""
    if isinstance(value, Rows):
        value = value.data
    if _is_array(value):
        shape = value.shape
        good = (len(shape) == 2 and shape[1] == width) or (
            len(shape) == 1 and shape[0] % width == 0)
        if not good:
            raise ValueError(f"{what}: an array of shape {tuple(shape)} isn't rows of {width}")
        if code != "d" and value.size and value.min() < 0:
            raise ValueError(f"{what}: {value.min()} isn't a number from 0 up")
        out = _array(code)
        out.frombytes(value.astype(_DTYPES[code]).tobytes())
        return out
    if isinstance(value, (memoryview, _array)):
        if isinstance(value, memoryview) and value.ndim != 1:
            value = value.cast("B").cast(value.format)
        if len(value) % width:
            raise ValueError(f"{what}: {len(value)} numbers don't make rows of {width}")
        return _copied(value, code)
    out = _array(code)
    if width == 1:
        out.extend(value)
        return out
    for n, row in enumerate(value):
        row = tuple(row)
        if len(row) != width:
            raise ValueError(f"{what}: row {n} has {len(row)} numbers, not {width}")
        out.extend(row)
    return out


class Rows(_MutableSequence):
    """A list of numbers, or of (x, y, ...) tuples, over one buffer.

    `data` is that buffer: x0, y0, z0, x1 ... Until the first change it is
    the packet itself and read only."""

    __slots__ = ("data", "width", "changed", "_what")

    def __init__(self, data, width, what, changed=False):
        self.data = data
        self.width = width
        self.changed = changed
        self._what = what

    @classmethod
    def _of(cls, value, code, width, what):
        return cls(_flat(value, code, width, what), width, what, True)

    def _own(self):
        if not isinstance(self.data, _array):
            self.data = _copied(self.data, self.data.format)
        self.changed = True
        return self.data

    def _resize(self, change):
        """Runs `change` on the data, which may grow or shrink it."""
        data = self._own()
        try:
            change(data)
        except BufferError:
            # A NumPy array or memoryview still looks at the old data.
            self.data = _copied(data, data.typecode)
            change(self.data)

    def __len__(self):
        return len(self.data) // self.width

    def _row(self, i):
        n = len(self)
        i = i.__index__()
        if i < 0:
            i += n
        if not 0 <= i < n:
            raise IndexError(f"{self._what}: no {i} in {n}")
        return i * self.width

    def __getitem__(self, i):
        if isinstance(i, slice):
            return [self[n] for n in range(*i.indices(len(self)))]
        at = self._row(i)
        if self.width == 1:
            return self.data[at]
        return tuple(self.data[at:at + self.width])

    def __iter__(self):
        numbers = iter(self.data)
        return numbers if self.width == 1 else zip(*[numbers] * self.width)

    def _typecode(self):
        return self.data.typecode if isinstance(self.data, _array) else self.data.format

    def __setitem__(self, i, value):
        code = self._typecode()
        if isinstance(i, slice):
            start, stop, step = i.indices(len(self))
            rows = _flat(value, code, self.width, self._what)
            if step != 1:
                rows = Rows(rows, self.width, self._what)
                places = range(start, stop, step)
                if len(places) != len(rows):
                    raise ValueError(f"{self._what}: {len(rows)} rows for {len(places)} places")
                for place, row in zip(places, rows):
                    self[place] = row
                return
            stop = max(start, stop)

            def change(data):
                data[start * self.width:stop * self.width] = rows
            self._resize(change)
            return
        at = self._row(i)
        self._own()[at:at + self.width] = self._one(value, code)

    def _one(self, value, code):
        """One row's numbers."""
        row = _array(code, (value,) if self.width == 1 else value)
        if len(row) != self.width:
            raise ValueError(f"{self._what}: a row has {self.width} numbers, not {len(row)}")
        return row

    def __delitem__(self, i):
        if isinstance(i, slice):
            gone = set(range(*i.indices(len(self))))
            left = (row for n, row in enumerate(self) if n not in gone)
            self.data = _flat(left, self._typecode(), self.width, self._what)
            self.changed = True
            return
        at = self._row(i)

        def change(data):
            del data[at:at + self.width]
        self._resize(change)

    def insert(self, i, value):
        i = slice(i, None).indices(len(self))[0]
        self[i:i] = [value]

    def append(self, value):
        row = self._one(value, self._typecode())
        self._resize(lambda data: data.extend(row))

    def extend(self, values):
        rows = _flat(values, self._typecode(), self.width, self._what)
        self._resize(lambda data: data.extend(rows))

    def __eq__(self, other):
        try:
            return len(self) == len(other) and all(a == b for a, b in zip(self, other))
        except TypeError:
            return NotImplemented

    __hash__ = None

    def __repr__(self):
        return f"<{len(self)} {self._what}>"

    def __array__(self, dtype=None, copy=None):
        import numpy
        out = numpy.frombuffer(self.data, dtype=_DTYPES[self._typecode()])
        if self.width != 1:
            out = out.reshape(-1, self.width)
        if dtype is not None and out.dtype != numpy.dtype(dtype):
            return out.astype(dtype)
        return out.copy() if copy else out


class _Lazy(_MutableSequence):
    """A list whose entries are read from the packet until one changes.

    One with an entry per polygon goes with the mesh's polygons: deleting or
    adding one of those renumbers it, and a new polygon's entry is None."""

    def __init__(self, count, read, what, polygons=None):
        self._count = count
        self._read = read
        self._what = what
        self._list = None
        # The packet's polygons, to find an entry by where its polygon was.
        self._polygons = polygons

    def _moved(self):
        """Where each polygon was, once some were deleted or added."""
        polygons = self._polygons
        return polygons._sources if polygons is not None and polygons._renumbered else None

    def _length(self):
        moved = self._moved()
        return self._count if moved is None else len(moved)

    def _at(self, i):
        moved = self._moved()
        if moved is None:
            return self._read(i)
        return self._new(i) if moved[i] is None else self._read(moved[i])

    def _new(self, i):
        return None

    @property
    def changed(self):
        return self._list is not None

    def _check(self, value):
        return value

    def _own(self):
        if self._list is None:
            self._list = [self._at(i) for i in range(self._length())]
        return self._list

    def __len__(self):
        return self._length() if self._list is None else len(self._list)

    def __getitem__(self, i):
        if self._list is not None:
            return self._list[i]
        count = self._length()
        if isinstance(i, slice):
            return [self._at(n) for n in range(*i.indices(count))]
        n = i.__index__()
        if n < 0:
            n += count
        if not 0 <= n < count:
            raise IndexError(f"{self._what}: no {i} in {count}")
        return self._at(n)

    def __setitem__(self, i, value):
        if isinstance(i, slice):
            value = [self._check(v) for v in value]
        else:
            value = self._check(value)
        self._own()[i] = value

    def __delitem__(self, i):
        del self._own()[i]

    def insert(self, i, value):
        self._own().insert(i, self._check(value))

    def __eq__(self, other):
        try:
            return len(self) == len(other) and all(
                a == b for a, b in zip(self, other))
        except TypeError:
            return NotImplemented

    __hash__ = None

    def __repr__(self):
        return f"<{len(self)} {self._what}>"


class _Partners(_Lazy):
    """Each point's mirror partner, None for a point without one."""

    def __init__(self, view):
        super().__init__(
            len(view), lambda i: None if view[i] == _NONE else view[i], "mirror points")


class _Unsaid(_Lazy):
    """A tag a mesh made from nothing doesn't have yet: None per polygon."""

    def __init__(self, mesh, what):
        super().__init__(0, lambda i: None, what)
        self._mesh = mesh

    def _length(self):
        return len(self._mesh.polygons)


def _taken(what, check, values):
    """`values` as a changed _Lazy."""
    out = _Lazy(0, None, what)
    out._check = check
    out._list = [check(v) for v in values]
    return out


def _corners(value):
    return tuple(p.__index__() for p in value)


class Polygons(_Lazy):
    """Each polygon as a tuple of point indices.

    `offsets` and `corners` are the same as flat buffers: polygon i has
    corners[offsets[i]:offsets[i + 1]]. Changing a polygon in place, adding
    and deleting keep track of which polygon each one was: tags and UVs stay
    with theirs."""

    def __init__(self, offsets, corners, changed=False):
        super().__init__(len(offsets) - 1, self._polygon, "polygons")
        self._offsets = offsets
        self._corners = corners
        # The offsets as they came, which a packet's corner maps go with.
        self._first = offsets.data
        self._given = changed
        self._sources = None
        self._renumbered = False
        # The changed lists with an entry per polygon (`Mesh._beside`).
        self._others = tuple

    @classmethod
    def _of(cls, value):
        if isinstance(value, Polygons):
            value = list(value)
        out = cls(Rows(_array("I", [0]), 1, "polygon offsets"),
                  Rows(_array("I"), 1, "polygon corners"), True)
        out._list = [_corners(p) for p in value]
        return out

    def _polygon(self, i):
        offsets = self._offsets.data
        return tuple(self._corners.data[offsets[i]:offsets[i + 1]])

    def _check(self, value):
        return _corners(value)

    @property
    def changed(self):
        return self._given or self._list is not None

    def _own(self):
        if self._list is None:
            super()._own()
            if not self._given:
                self._sources = list(range(len(self._list)))
        return self._list

    def _flatten(self):
        """Offsets and corners up to date with the list."""
        if self._list is None:
            return
        offsets, corners = _array("I", [0]), _array("I")
        for polygon in self._list:
            corners.extend(polygon)
            offsets.append(len(corners))
        self._offsets = Rows(offsets, 1, "polygon offsets", True)
        self._corners = Rows(corners, 1, "polygon corners", True)

    @property
    def offsets(self):
        self._flatten()
        return _read_only(self._offsets)

    @property
    def corners(self):
        self._flatten()
        return _read_only(self._corners)

    def _renumber(self, change):
        """`change` made to everything that has an entry per polygon."""
        for one in self._others():
            change(one._own())
        if self._sources is not None:
            change(self._sources)
        self._renumbered = True

    def __setitem__(self, i, value):
        polygons = self._own()
        if not isinstance(i, slice):
            # The same polygon with other points.
            polygons[i] = _corners(value)
            return
        value = [_corners(v) for v in value]
        same = len(polygons[i]) == len(value)
        polygons[i] = value
        if not same:
            def change(entries):
                entries[i] = [None] * len(value)
            self._renumber(change)

    def __delitem__(self, i):
        del self._own()[i]

        def change(entries):
            del entries[i]
        self._renumber(change)

    def insert(self, i, value):
        self._own().insert(i, _corners(value))
        self._renumber(lambda entries: entries.insert(i, None))


def _read_only(rows):
    """A buffer of `rows` that a kit can read but not write by mistake."""
    return Rows(memoryview(rows.data).toreadonly(), rows.width, rows._what)


class PointMap(_MutableMapping):
    """A vertex map with a value at some points: {point: value}.

    `data` is every point's value in one buffer (0 where there is none) and
    `present` says which points have one. numpy.asarray(map) has a row per
    point; assign an array like it to give every point a value."""

    def __init__(self, rows, present, changed=False):
        self._rows = rows
        self._present = present
        self.changed = changed

    @classmethod
    def _of(cls, value, width, what):
        if isinstance(value, PointMap):
            present = None if value._present is None else bytearray(value._present)
            return cls(Rows._of(value._rows, "d", width, what), present, True)
        if not isinstance(value, _Mapping):
            return cls(Rows._of(value, "d", width, what), None, True)
        count = max(value, default=-1) + 1
        if min(value, default=0) < 0:
            raise ValueError(f"{what}: point {min(value)} isn't from 0 up")
        rows = Rows(_array("d", bytes(8 * width * count)), width, what)
        data, present = rows.data, bytearray(count)
        for point, row in value.items():
            data[point * width:(point + 1) * width] = rows._one(row, "d")
            present[point] = 1
        return cls(rows, present, True)

    @property
    def data(self):
        return self._rows.data

    @property
    def present(self):
        if self._present is None:
            return memoryview(b"\1" * len(self._rows))
        return memoryview(self._present).toreadonly()

    def _own(self):
        if not isinstance(self._present, bytearray):
            self._present = bytearray(self.present)
        self.changed = True
        return self._present

    def _has(self, point):
        try:
            point = point.__index__()
        except AttributeError:
            return False
        return 0 <= point < len(self._rows) and (
            self._present is None or self._present[point] != 0)

    def __getitem__(self, point):
        if not self._has(point):
            raise KeyError(point)
        return self._rows[point]

    def __contains__(self, point):
        return self._has(point)

    def __setitem__(self, point, value):
        point = point.__index__()
        if point < 0:
            raise KeyError(f"{self._rows._what}: point {point} isn't from 0 up")
        present = self._own()
        more = point + 1 - len(self._rows)
        if more > 0:
            blank = _array("d", bytes(8 * self._rows.width * more))
            self._rows.extend(blank)
            present.extend(bytes(more))
        self._rows[point] = value
        present[point] = 1

    def __delitem__(self, point):
        if not self._has(point):
            raise KeyError(point)
        self._own()[point] = 0

    def __iter__(self):
        if self._present is None:
            return iter(range(len(self._rows)))
        return (p for p, there in enumerate(self._present) if there)

    def __len__(self):
        if self._present is None:
            return len(self._rows)
        return len(self._rows) - self._present.count(0) if isinstance(
            self._present, bytearray) else sum(self._present)

    def _follow(self, sources):
        """The values of each point's source, for renumbered points."""
        rows, width = self._rows, self._rows.width
        values = {p: rows[s] for p, s in enumerate(sources) if s is not None and self._has(s)}
        made = PointMap._of(values, width, rows._what)
        self._rows, self._present, self.changed = made._rows, made._present, True

    def __repr__(self):
        return f"<{self._rows._what}: {len(self)} points>"

    def __array__(self, dtype=None, copy=None):
        return self._rows.__array__(dtype, copy)


class CornerMap(_Lazy):
    """A vertex map with a value per polygon corner, such as UVs: per
    polygon a tuple with a value, or None, for each of its corners.

    `data` is every corner's value in one buffer, in the order of
    mesh.polygons.corners, and `present` says which corners have one.
    numpy.asarray(map) has a row per corner; assign an array like it to
    give every corner a value."""

    def __init__(self, rows, present, polygons, changed=False):
        # The corners the values go with.
        self._offsets = polygons._offsets.data if changed else polygons._first
        super().__init__(len(self._offsets) - 1, self._polygon, rows._what,
                         None if changed else polygons)
        self._rows = rows
        self._present = present
        self._given = changed

    @classmethod
    def _of(cls, value, width, what, polygons):
        polygons._flatten()
        if isinstance(value, CornerMap):
            if value._list is None:
                present = None if value._present is None else bytearray(value._present)
                return cls(Rows._of(value._rows, "d", width, what), present, polygons, True)
            value = value._list
        if _is_array(value) or isinstance(value, (memoryview, _array)):
            return cls(Rows._of(value, "d", width, what), None, polygons, True)
        out = cls(Rows(_array("d"), width, what), None, polygons, True)
        out._list = [out._check(v) for v in value]
        return out

    @property
    def changed(self):
        return self._given or self._list is not None

    def _polygon(self, i):
        rows, present = self._rows, self._present
        return tuple(rows[c] if present is None or present[c] else None
                     for c in range(self._offsets[i], self._offsets[i + 1]))

    def _new(self, i):
        return (None,) * len(self._polygons[i])

    def _check(self, value):
        if value is None:
            return None
        width = self._rows.width

        def corner(v):
            if v is None:
                return None
            if width == 1:
                return float(v)
            v = tuple(v)
            if len(v) != width:
                raise ValueError(f"{self._what}: a corner has {width} numbers, not {len(v)}")
            return v
        return tuple(corner(v) for v in value)

    def _flatten(self, polygons):
        """Values and presence by corner, for the polygons as they are now."""
        if self._list is None:
            return self._rows, self._present
        if len(self._list) != len(polygons):
            raise ValueError(f"{self._what}: {len(self._list)} polygons in the map, "
                             f"{len(polygons)} in the mesh")
        width = self._rows.width
        blank = (0.0,) * width
        data, present = _array("d"), bytearray()
        for f, (row, polygon) in enumerate(zip(self._list, polygons)):
            if row is None:
                row = (None,) * len(polygon)
            if len(row) != len(polygon):
                raise ValueError(f"{self._what}, polygon {f}: {len(row)} values for "
                                 f"{len(polygon)} corners")
            for value in row:
                present.append(value is not None)
                if value is None:
                    data.extend(blank)
                elif width == 1:
                    data.append(value)
                else:
                    data.extend(value)
        return Rows(data, width, self._what, True), present

    def _follow(self, before, polygons, sources, moved):
        """Each polygon's values from its source, corner by point."""
        out = []
        for polygon, source in zip(polygons, sources):
            if source is None:
                out.append(None)
                continue
            values = dict(zip(before[source], self._read(source)))
            out.append(tuple(values.get(p if moved is None else moved[p]) for p in polygon))
        self._list = out

    @property
    def data(self):
        if self._list is not None or self._moved() is not None:
            raise ValueError(f"{self._what}: read the flat values before changing polygons")
        return self._rows.data

    @property
    def present(self):
        if self._list is not None or self._moved() is not None:
            raise ValueError(f"{self._what}: read the flat values before changing polygons")
        if self._present is None:
            return memoryview(b"\1" * len(self._rows))
        return memoryview(self._present).toreadonly()

    def __array__(self, dtype=None, copy=None):
        self.data
        return self._rows.__array__(dtype, copy)


class Maps(_MutableMapping):
    """The mesh's maps of one kind by name. Assign a map to add or replace
    one, delete it to drop it."""

    def __init__(self, make):
        self._maps = {}
        self._make = make

    def __getitem__(self, name):
        return self._maps[name]

    def __setitem__(self, name, value):
        made = self._make(str(name), value)
        old = self._maps.get(name)
        for switch in ("absolute", "rgba"):
            # A morph stays an absolute one when its values change.
            if hasattr(made, switch) and not getattr(made, switch):
                setattr(made, switch, getattr(value, switch, getattr(old, switch, False)))
        self._maps[str(name)] = made

    def __delitem__(self, name):
        del self._maps[name]

    def __iter__(self):
        return iter(self._maps)

    def __len__(self):
        return len(self._maps)

    def __repr__(self):
        return f"<maps {', '.join(self._maps) or 'none'}>"


def _edge(edge):
    a, b = edge
    return (a, b) if a < b else (b, a)


class Creases(_MutableMapping):
    """Edge weights: {(point, point): weight}, the points in either order."""

    def __init__(self, items=()):
        self._items = {_edge(e): float(w) for e, w in items}

    def __getitem__(self, edge):
        return self._items[_edge(edge)]

    def __setitem__(self, edge, weight):
        self._items[_edge(edge)] = float(weight)

    def __delitem__(self, edge):
        del self._items[_edge(edge)]

    def __iter__(self):
        return iter(self._items)

    def __len__(self):
        return len(self._items)

    def __repr__(self):
        return f"<{len(self)} edge weights>"


def _creases_of(value):
    if isinstance(value, _Mapping):
        return Creases(value.items())
    # mesh_get's shape: (a, b, weight).
    return Creases(((a, b), w) for a, b, w in value)


def _color_rows(value):
    """RGB or RGBA values as RGBA, and whether any had an alpha."""
    if _is_array(value):
        if len(value.shape) == 2 and value.shape[1] == 3:
            out = _array("d", [1.0]) * (4 * value.shape[0])
            flat = _flat(value, "d", 3, "colours")
            for channel in range(3):
                out[channel::4] = flat[channel::3]
            return out, False
        return value, True
    alpha = False

    def four(color):
        nonlocal alpha
        if color is None:
            return None
        color = tuple(color)
        if len(color) == 3:
            return color + (1.0,)
        alpha = True
        return color
    if isinstance(value, _Mapping):
        return {p: four(c) for p, c in value.items()}, alpha
    return [four(c) for c in value], alpha


def _point_color(name, value):
    what = f"colour map {name!r}"
    if isinstance(value, PointMap):
        out = PointMap._of(value, 4, what)
        out.rgba = getattr(value, "rgba", False)
        return out
    value, alpha = _color_rows(value)
    out = PointMap._of(value, 4, what)
    out.rgba = alpha
    return out


def _tag(value):
    if value is not None and not isinstance(value, str):
        raise TypeError(f"a material or part is a name or None, not {value!r}")
    return value


def _kind(value):
    if value is not None and value not in _KIND_CODES:
        raise ValueError(f"{value!r} isn't a polygon kind: use {', '.join(_KINDS)}")
    return value


def _switch(value):
    return None if value is None else bool(value)


class _Reader:
    """A packet's table."""

    def __init__(self, data):
        self.view = memoryview(data).toreadonly()
        magic, major, _minor, _head, entry_bytes, _total, self.basis, table, count, self.meshes, _ = (
            _HEADER.unpack_from(self.view))
        if magic != _MAGIC or major != _MAJOR:
            raise ValueError("not a mesh packet this Operandi module reads")
        self.entries = [dict() for _ in range(self.meshes)]
        strings = {}
        for n in range(count):
            mesh, kind, element, width, name, domain, flags, _, offset, rows, presence, _ = (
                _ENTRY.unpack_from(self.view, table + n * entry_bytes))
            code = _TYPECODES.get(element)
            if code is None:
                continue
            size = rows * width * _array(code).itemsize
            # An empty view can't be cast.
            view = self.view[offset:offset + size].cast(code) if size else memoryview(_array(code))
            there = self.view[presence:presence + rows] if presence else None
            if kind in (_STRING_ENDS, _STRING_BYTES):
                strings[kind] = view
            else:
                self.entries[mesh][kind, domain, name] = (view, width, flags, there)
        ends = strings.get(_STRING_ENDS, ())
        text = strings.get(_STRING_BYTES, b"")
        self.names = [bytes(text[a:b]).decode() for a, b in zip(ends, ends[1:])]

    def find(self, mesh, kind):
        for (k, domain, name), entry in self.entries[mesh].items():
            if k == kind:
                return domain, name, entry
        return None

    def each(self, mesh, kind, domain):
        for (k, d, name), entry in self.entries[mesh].items():
            if k == kind and d == domain:
                yield self.names[name], entry


class _Writer:
    def __init__(self, basis):
        self.basis = basis
        self.parts = [bytes(_HEADER.size)]
        self.size = _HEADER.size
        self.entries = []
        self.names = {}

    def name(self, text):
        return self.names.setdefault(text, len(self.names))

    def _put(self, data):
        data = memoryview(data).cast("B")
        at = self.size
        padding = -len(data) % 8
        self.parts += (data, bytes(padding))
        self.size += len(data) + padding
        return at

    def write(self, kind, domain, code, data, width=1, name=_NONE, flags=0, present=None):
        offset = self._put(data) if len(data) else 0
        presence = 0
        if present is not None and 0 in bytes(present):
            presence = self._put(present)
        self.entries.append(_ENTRY.pack(_MAIN, kind, _CODES[code], width, name, domain, flags, 0,
                                        offset, len(data) // width, presence, 0))

    def keep(self, kind, domain, name=_NONE):
        self.entries.append(_ENTRY.pack(
            _MAIN, kind, _CODES["B"], 1, name, domain, _KEEP, 0, 0, 0, 0, 0))

    def finish(self):
        if self.names:
            ends, text = _array("I", [0]), bytearray()
            for name in self.names:
                text += name.encode()
                ends.append(len(text))
            self.write(_STRING_ENDS, _ANY, "I", ends)
            self.write(_STRING_BYTES, _ANY, "B", text)
        table = self.size
        self.parts += self.entries
        total = table + len(self.entries) * _ENTRY.size
        self.parts[0] = _HEADER.pack(_MAGIC, _MAJOR, _MINOR, _HEADER.size, _ENTRY.size, total,
                                     self.basis, table, len(self.entries), 1, 0)
        return b"".join(self.parts)


# The attributes with one value per polygon and how each is checked.
_TAGS = {"materials": _tag, "parts": _tag, "kinds": _kind, "smooth": _switch}
# The replica maps: their stream and numbers per point.
_REPLICAS = {"rotations": (_ROTATIONS, 3), "scales": (_SCALES, 3), "members": (_MEMBERS, 1)}
# The vertex maps: attribute, stream and what has a value.
_MAPS = (("uvs", _MAP_UV, _CORNER),
         ("weights", _MAP_WEIGHT, _POINT), ("corner_weights", _MAP_WEIGHT, _CORNER),
         ("colors", _MAP_COLOR, _POINT), ("corner_colors", _MAP_COLOR, _CORNER),
         ("morphs", _MAP_MORPH, _POINT))
# The names an API 2 function gets some of these under.
_ALIASES = {"selection": "selected", "links": "inputs"}


class Mesh:
    """A whole mesh: points, polygons and everything on them.

    points        list of (x, y, z), metres in the item's space
    polygons      list of tuples of point indices
    materials     a name per polygon
    parts         a name or None per polygon
    kinds         "face", "subdiv", "catmull_clark", "patch", "line",
                  "curve", "bspline", "bezier" or "closed_..." per polygon
    smooth        True or False per polygon
    uvs           {map: per polygon a tuple of (u, v) or None per corner}
    weights       {map: {point: weight}}; corner_weights by corner like uvs
    colors        {map: {point: (r, g, b, a)}}; corner_colors by corner
    morphs        {map: {point: (x, y, z)}}, offsets, or positions when the
                  map's `absolute` is True
    creases       {(point, point): edge weight}
    rotations, scales, members
                  {point: value}: what a Replicator reads from its points
    source_points, source_polygons
                  which point or polygon of the mesh you got each one here
                  was, None for a new one. Needed only after renumbering.

    In a mesh Operandi gives you, also:

    selected      indices of what the step works on, or None for the whole
                  mesh; `selected_element` is "polygon", "point" or "edge"
                  (an edge is a pair of points)
    falloff       a weight per point from 0 to 1, or None for 1 everywhere
    mirror_points for a tool while Symmetry is on: each point's partner on
                  the other side, or None
    inputs        the step's linked items as meshes, in this item's space
    cage_polygons for a subdivided mesh, the polygon of the unsmoothed one
                  that each polygon came from
    item, name, world
                  the item, its name and its place: four lists, the X, Y
                  and Z axes and the position (world[3])

    Change it and return it, or build a new one: Mesh(points, polygons)."""

    # A misspelt attribute is an error, not lost.
    __slots__ = ("_basis", "_kept", "_keeping", "_packet", "_raw", "_own", "_came", "selected",
                 "selected_element", "falloff", "mirror_points", "inputs", "item", "name", "world",
                 "cage_polygons", "source_points", "source_polygons")

    def __init__(self, points=(), polygons=(), **data):
        self._basis = 0
        # The streams that may still go back as "leave it"; None: all.
        self._kept = None
        self._packet = None
        self._raw = {}
        self._own = {}
        # The packet's polygons, whatever they are now.
        self._came = None
        self.selected = None
        self.selected_element = "polygon"
        self.falloff = None
        self.mirror_points = None
        self.inputs = []
        self.item = None
        self.name = ""
        self.world = None
        self.cage_polygons = None
        self.source_points = None
        self.source_polygons = None
        self.points = points
        self.polygons = polygons
        for key, value in data.items():
            if key not in _GIVEN:
                raise TypeError(f"Mesh has no {key}")
            if value is not None:
                setattr(self, key, value)

    # -- reading a packet

    @classmethod
    def _read(cls, data):
        packet = _Reader(data)
        meshes = [cls._from(packet, n) for n in range(packet.meshes)]
        mesh = meshes[_MAIN]
        mesh._basis = packet.basis
        mesh.inputs = meshes[1:]
        return mesh

    @classmethod
    def _from(cls, packet, at):
        self = cls()
        self._packet = packet
        self._raw = packet.entries[at]
        self._own = {}

        def rows(kind, what):
            view, width, _, _ = packet.find(at, kind)[2]
            return Rows(view, width, what)
        self._own["points"] = rows(_POSITIONS, "points")
        self._put_polygons(Polygons(rows(_FACE_OFFSETS, "polygon offsets"),
                                    rows(_CORNER_POINTS, "polygon corners")))
        self._came = self.polygons
        found = packet.find(at, _SELECTED)
        if found:
            domain, _, (view, width, _, _) = found
            self.selected = list(Rows(view, width, "selected"))
            self.selected_element = _DOMAIN_NAMES[domain]
        found = packet.find(at, _FALLOFF)
        if found:
            self.falloff = Rows(found[2][0], 1, "falloff weights")
        found = packet.find(at, _MIRROR_POINTS)
        if found:
            self.mirror_points = _Partners(found[2][0])
        found = packet.find(at, _SOURCE_POLYGONS)
        if found:
            self.cage_polygons = Rows(found[2][0], 1, "cage polygons")
        found = packet.find(at, _ITEM_ID)
        if found:
            self.item = found[2][0][0]
            self.name = packet.names[found[1]]
        found = packet.find(at, _ITEM_WORLD)
        if found:
            world = found[2][0]
            self.world = [list(world[n:n + 4]) for n in range(0, 16, 4)]
        return self

    def _entry(self, kind, domain):
        return self._raw.get((kind, domain, _NONE))

    # -- the attributes, made when first asked for

    @property
    def points(self):
        return self._own["points"]

    @points.setter
    def points(self, value):
        self._own["points"] = Rows._of(value, "d", 3, "points")

    @property
    def polygons(self):
        return self._own["polygons"]

    @polygons.setter
    def polygons(self, value):
        if value is not self._own.get("polygons"):
            self._put_polygons(Polygons._of(value))

    def _put_polygons(self, polygons):
        polygons._others = self._beside
        self._own["polygons"] = polygons

    def _beside(self):
        """The changed lists with an entry per polygon."""
        lists = [self._own[key] for key in _TAGS if key in self._own]
        for key, _, domain in _MAPS:
            if domain == _CORNER and key in self._own:
                lists.extend(self._own[key].values())
        return [one for one in lists if one.changed]

    def set_polygons(self, offsets, corners):
        """The polygons as two flat buffers (polygon i has
        corners[offsets[i]:offsets[i + 1]]), the quick way for big meshes."""
        offsets = Rows._of(offsets, "I", 1, "polygon offsets")
        corners = Rows._of(corners, "I", 1, "polygon corners")
        ends = offsets.data
        if not len(ends) or ends[0] != 0 or ends[-1] != len(corners):
            raise ValueError("offsets start at 0 and end at the number of corners")
        self._put_polygons(Polygons(offsets, corners, True))

    def _tags(self, key):
        if key in self._own:
            return self._own[key]
        kind = {"materials": _FACE_MATERIAL, "parts": _FACE_PART,
                "kinds": _FACE_KIND, "smooth": _FACE_FLAGS}[key]
        entry = self._entry(kind, _POLYGON)
        if entry is None:
            made = _Unsaid(self, key)
        else:
            view = entry[0]
            if key in ("materials", "parts"):
                names = self._packet.names

                def read(i):
                    index = view[i]
                    return None if index == _NONE else names[index]
            elif key == "kinds":
                def read(i):
                    return _KINDS[view[i]]
            else:
                def read(i):
                    return bool(view[i] & _SMOOTH)
            made = _Lazy(len(view), read, key, self._came)
        made._check = _TAGS[key]
        self._own[key] = made
        return made

    def _maps(self, key):
        if key in self._own:
            return self._own[key]
        kind, domain, width, make = {
            "uvs": (_MAP_UV, _CORNER, 2, self._corner_map("UV map", 2)),
            "weights": (_MAP_WEIGHT, _POINT, 1, lambda name, v: PointMap._of(
                v, 1, f"weight map {name!r}")),
            "corner_weights": (_MAP_WEIGHT, _CORNER, 1, self._corner_map("weight map", 1)),
            "colors": (_MAP_COLOR, _POINT, 4, _point_color),
            "corner_colors": (_MAP_COLOR, _CORNER, 4, self._corner_color),
            "morphs": (_MAP_MORPH, _POINT, 3, _morph),
        }[key]
        maps = Maps(make)
        if self._packet:
            word = {_MAP_UV: "UV", _MAP_WEIGHT: "weight", _MAP_COLOR: "colour",
                    _MAP_MORPH: "morph"}[kind]
            for name, (view, _, flags, present) in self._each(kind, domain):
                rows = Rows(view, width, f"{word} map {name!r}")
                if domain == _POINT:
                    made = PointMap(rows, present)
                else:
                    made = CornerMap(rows, present, self._came)
                if kind == _MAP_COLOR:
                    made.rgba = bool(flags & _RGBA)
                if kind == _MAP_MORPH:
                    made.absolute = bool(flags & _ABSOLUTE)
                maps._maps[name] = made
        self._own[key] = maps
        return maps

    @property
    def current_uvs(self):
        """The name of the selected UV map, or None."""
        return next((name for name, entry in self._each(_MAP_UV, _CORNER)
                     if entry[2] & _CURRENT), None)

    def _each(self, kind, domain):
        for (k, d, name), entry in self._raw.items():
            if k == kind and d == domain:
                yield self._packet.names[name], entry

    def _corner_map(self, word, width):
        def make(name, value):
            return CornerMap._of(value, width, f"{word} {name!r}", self.polygons)
        return make

    def _corner_color(self, name, value):
        what = f"colour map {name!r}"
        if isinstance(value, CornerMap):
            out = CornerMap._of(value, 4, what, self.polygons)
            out.rgba = getattr(value, "rgba", False)
            return out
        if _is_array(value):
            value, alpha = _color_rows(value)
        else:
            alpha = False
            polygons = []
            for polygon in value:
                if polygon is not None:
                    polygon, one = _color_rows(polygon)
                    alpha |= one
                polygons.append(polygon)
            value = polygons
        out = CornerMap._of(value, 4, what, self.polygons)
        out.rgba = alpha
        return out

    def _replica(self, key):
        if key not in self._own:
            kind, width = _REPLICAS[key]
            entry = self._entry(kind, _POINT)
            if entry is None:
                self._own[key] = PointMap(Rows(_array("d"), width, key), None)
            else:
                self._own[key] = PointMap(Rows(entry[0], width, key), entry[3])
        return self._own[key]

    @property
    def creases(self):
        if "creases" not in self._own:
            self._own["creases"] = self._packet_creases()
        return self._own["creases"]

    @creases.setter
    def creases(self, value):
        self._own["creases"] = _creases_of(value)

    def _packet_creases(self):
        edges = self._entry(_CREASE_EDGES, _EDGE)
        if edges is None:
            return Creases()
        weights = self._entry(_CREASE_WEIGHTS, _EDGE)
        return Creases(zip(Rows(edges[0], 2, "edges"), weights[0]))

    def __getitem__(self, key):
        key = _ALIASES.get(key, key)
        if key in _GIVEN or key in _TOLD:
            return getattr(self, key)
        raise KeyError(key)

    def __setitem__(self, key, value):
        if key not in _GIVEN:
            raise KeyError(key)
        setattr(self, key, value)

    def __repr__(self):
        return f"<Mesh: {len(self.points)} points, {len(self.polygons)} polygons>"

    # -- building

    def add_point(self, position):
        """Adds a point and returns its index."""
        self.points.append(position)
        return len(self.points) - 1

    def add_polygon(self, points, material=None, part=None, kind=None, smooth=None):
        """Adds a polygon and returns its index. What isn't given is as for
        any new polygon: the mesh's first material, no part, smooth, and
        its kind (a mesh of nothing but subdivision polygons gets another)."""
        index = len(self.polygons)
        self.polygons.append(points)
        given = {"materials": material, "parts": part, "kinds": kind, "smooth": smooth}
        for key, value in given.items():
            if value is not None:
                self._tags(key)[index] = value
        return index

    # -- writing a packet

    def _write(self, keep, selected=False):
        """The packet of this mesh. With `keep`, what didn't change is said
        to be as it was; without, it is written out. `selected` writes the
        selection too."""
        out = _Writer(self._basis if keep else 0)
        if not keep and self._packet is not None:
            self._settle()
        self._keeping = set()

        def same(kind, domain, name=_NONE, label=None):
            """An untouched stream."""
            named = _NONE if label is None else out.name(label)
            if keep and (self._kept is None or (kind, domain, label) in self._kept):
                self._keeping.add((kind, domain, label))
                out.keep(kind, domain, named)
                return
            entry = self._raw.get((kind, domain, name))
            if entry is not None:
                view, width, flags, present = entry
                out.write(kind, domain, view.format, view, width, named, flags, present)

        points, polygons = self.points, self.polygons
        if points.changed:
            out.write(_POSITIONS, _POINT, "d", points.data, 3)
        else:
            same(_POSITIONS, _POINT)
        polygons._flatten()
        if polygons.changed:
            out.write(_FACE_OFFSETS, _POLYGON, "I", polygons._offsets.data)
            out.write(_CORNER_POINTS, _CORNER, "I", polygons._corners.data)
        else:
            same(_FACE_OFFSETS, _POLYGON)
            same(_CORNER_POINTS, _CORNER)
        self._write_sources(out, keep)
        self._write_tags(out, same, keep)
        self._write_maps(out, same)
        self._write_creases(out, same)
        if selected:
            self._write_selected(out)
        return out.finish()

    def _write_selected(self, out):
        element, numbers = self._picked()
        out.write(_SELECTED, _ELEMENT_DOMAINS[element], "I", numbers, 2 if element == "edge" else 1)

    def _picked(self):
        """What is selected: the element's name and the flat numbers."""
        element = self.selected_element
        if element not in _ELEMENT_DOMAINS:
            raise ValueError(f"selected_element: {element!r} isn't polygon, point or edge")
        picked = () if self.selected is None else self.selected
        return element, _flat(picked, "I", 2 if element == "edge" else 1, "selected")

    def _written(self, basis):
        """Operandi put this mesh on its item, numbered as before. What went
        there whole can't be left alone next time: the item has the new one."""
        self._basis = basis
        self._kept = self._keeping

    def _write_sources(self, out, keep):
        def write(kind, domain, sources):
            out.write(kind, domain, "I", _array(
                "I", (_NONE if s is None else s for s in sources)))
        # Without `keep` the numbers are another mesh's, unless this one was
        # made from nothing and its maker says what they are.
        if not keep and self._packet is not None:
            return
        if self.source_points is not None:
            write(_SOURCE_POINTS, _POINT, self.source_points)
        elif keep:
            out.keep(_SOURCE_POINTS, _POINT)
        if self.source_polygons is not None:
            write(_SOURCE_POLYGONS, _POLYGON, self.source_polygons)
        elif keep and self.polygons._sources is not None:
            write(_SOURCE_POLYGONS, _POLYGON, self.polygons._sources)

    def _write_tags(self, out, same, keep):
        count = len(self.polygons)

        def values(key, tags):
            if len(tags) != count:
                raise ValueError(f"{key}: {len(tags)} for {count} polygons, give one each")
            return tags
        for key, kind in (("materials", _FACE_MATERIAL), ("parts", _FACE_PART)):
            tags = self._own.get(key)
            if tags is None or not tags.changed:
                if keep:
                    same(kind, _POLYGON)
                    continue
                if self._entry(kind, _POLYGON) is None:
                    continue
                # The packet's numbers mean its own strings.
                tags = self._tags(key)
            out.write(kind, _POLYGON, "I", _array(
                "I", (_NONE if t is None else out.name(t) for t in values(key, tags))))
        kinds = self._own.get("kinds")
        if kinds is None or not kinds.changed:
            same(_FACE_KIND, _POLYGON)
        else:
            out.write(_FACE_KIND, _POLYGON, "B", bytearray(
                _UNSAID if k is None else _KIND_CODES[k] for k in values("kinds", kinds)))
        smooth = self._own.get("smooth")
        if smooth is None or not smooth.changed:
            same(_FACE_FLAGS, _POLYGON)
        else:
            out.write(_FACE_FLAGS, _POLYGON, "B", bytearray(
                _UNSAID if on is None else _SAME_ENDS | (_SMOOTH if on else 0)
                for on in values("smooth", smooth)))

    def _polygon_sources(self):
        """The packet's polygons, and which of them each one now was."""
        before = Polygons(Rows(self._entry(_FACE_OFFSETS, _POLYGON)[0], 1, "polygon offsets"),
                          Rows(self._entry(_CORNER_POINTS, _CORNER)[0], 1, "polygon corners"))
        sources = self.source_polygons or self.polygons._sources
        if sources is None:
            there = {polygon: f for f, polygon in reversed(list(enumerate(before)))}
            sources = [there.get(polygon) for polygon in self.polygons]
        return before, sources

    def _follow(self, made, domain):
        """Puts an untouched map where its points or polygons are now."""
        if domain == _POINT:
            if self.source_points is not None:
                made._follow(self.source_points)
        elif self.polygons.changed:
            before, sources = self._polygon_sources()
            made._follow(before, self.polygons, sources, self.source_points)

    def _settle(self):
        """Puts what wasn't touched where its points and polygons are now.
        Operandi does this for the mesh it gave; one that goes somewhere
        else is written whole."""
        moved = self.source_points
        polygons = self.polygons
        if moved is not None:
            now = {old: new for new, old in enumerate(moved) if old is not None}
            for key, kind, domain in _MAPS:
                if domain == _POINT:
                    for made in self._maps(key).values():
                        if not made.changed:
                            made._follow(moved)
            for key in _REPLICAS:
                if not self._replica(key).changed:
                    self._replica(key)._follow(moved)
            if "creases" not in self._own:
                self.creases = {(now[a], now[b]): w for (a, b), w in self.creases.items()
                                if a in now and b in now}
        if not polygons.changed:
            return
        before, sources = self._polygon_sources()
        for key in _TAGS:
            tags = self._tags(key)
            if not tags.changed:
                tags._list = [None if f is None else tags._read(f) for f in sources]
        for key, _, domain in _MAPS:
            if domain != _CORNER:
                continue
            for made in self._maps(key).values():
                if not made.changed:
                    made._follow(before, polygons, sources, moved)

    def _write_maps(self, out, same):
        for key, kind, domain in _MAPS:
            if key not in self._own:
                for (k, d, name) in self._raw:
                    if k == kind and d == domain:
                        same(kind, domain, name, self._packet.names[name])
                continue
            for name, made in self._own[key].items():
                flags = _RGBA * getattr(made, "rgba", False)
                flags |= _ABSOLUTE * getattr(made, "absolute", False)
                old = self._find(kind, domain, name)
                if (old is not None and not made.changed
                        and flags == self._raw[old][2] & (_RGBA | _ABSOLUTE)):
                    same(*old, name)
                    continue
                if old is not None and not made.changed:
                    # Only its switch changed.
                    self._follow(made, domain)
                if domain == _POINT:
                    self._write_point_map(out, kind, made, out.name(name), flags)
                else:
                    rows, present = made._flatten(self.polygons)
                    out.write(kind, domain, "d", rows.data, rows.width, out.name(name), flags,
                              present)
        for key, (kind, _) in _REPLICAS.items():
            made = self._own.get(key)
            if made is None or not made.changed:
                if self._entry(kind, _POINT) is not None:
                    same(kind, _POINT)
            elif len(made):
                self._write_point_map(out, kind, made, _NONE, 0)

    def _find(self, kind, domain, name):
        for (k, d, n) in self._raw:
            if k == kind and d == domain and self._packet.names[n] == name:
                return (k, d, n)
        return None

    def _write_point_map(self, out, kind, made, name, flags):
        rows, present = made._rows, made._present
        more = len(self.points) - len(rows)
        if more > 0 and present is not None:
            # The points after the last one named have no value.
            rows = Rows(_array("d", rows.data), rows.width, rows._what)
            rows.extend(_array("d", bytes(8 * rows.width * more)))
            present = bytearray(present) + bytes(more)
        elif more < 0 and present is not None and not any(memoryview(present)[more:]):
            rows = Rows(rows.data[:more * rows.width], rows.width, rows._what)
            present = present[:more]
        out.write(kind, _POINT, "d", rows.data, rows.width, name, flags, present)

    def _write_creases(self, out, same):
        creases = self._own.get("creases")
        if creases is None or (self._packet and creases._items == self._packet_creases()._items):
            if self._entry(_CREASE_EDGES, _EDGE) is not None:
                same(_CREASE_EDGES, _EDGE)
                same(_CREASE_WEIGHTS, _EDGE)
            return
        if creases:
            out.write(_CREASE_EDGES, _EDGE, "I", _array("I", (p for e in creases for p in e)), 2)
            out.write(_CREASE_WEIGHTS, _EDGE, "d", _array("d", creases.values()))


def _morph(name, value):
    out = PointMap._of(value, 3, f"morph map {name!r}")
    out.absolute = getattr(value, "absolute", False)
    return out


def _attributes():
    """The attributes that all work alike, put on the class."""
    def tags(key, check):
        def get(self):
            return self._tags(key)

        def put(self, value):
            self._own[key] = _taken(key, check, value)
        return property(get, put)

    def maps(key):
        def get(self):
            return self._maps(key)

        def put(self, value):
            made = Maps(self._maps(key)._make)
            # Reads the old maps' switches first (`Maps.__setitem__`).
            made._maps = {n: m for n, m in self._maps(key)._maps.items() if n in value}
            for name, one in value.items():
                if made._maps.get(name) is not one:
                    made[name] = one
            self._own[key] = made
        return property(get, put)

    def replica(key):
        width = _REPLICAS[key][1]

        def get(self):
            return self._replica(key)

        def put(self, value):
            self._own[key] = PointMap._of(value, width, key)
        return property(get, put)
    for key, check in _TAGS.items():
        setattr(Mesh, key, tags(key, check))
    for key, _, _ in _MAPS:
        setattr(Mesh, key, maps(key))
    for key in _REPLICAS:
        setattr(Mesh, key, replica(key))


_attributes()

# What a kit can give, by keyword or mesh["name"], and what it is only told.
_GIVEN = ("points", "polygons", *_TAGS, "uvs", "weights", "corner_weights", "colors",
          "corner_colors", "morphs", "creases", *_REPLICAS, "source_points", "source_polygons")
_TOLD = ("current_uvs", "selected", "selected_element", "falloff", "mirror_points", "inputs",
         "cage_polygons",
         "item", "name", "world")


class Context:
    """What a Mesh Stack step, a tool or a falloff runs in.

    time           the scene time in seconds, or None for one that doesn't
                   say `time = true`
    action_center  a tool's action centre, in the item's space: `position`
                   and its three `axes`. None without that layer.
    symmetry       the mirror plane, in the item's space: `normal`, `offset`
                   and `mirror(point)`. None while Symmetry is off or
                   without that layer.
    mode           a falloff's: what is being selected, "point", "edge",
                   "polygon" or "item". None for the others

    An event tool also has:

    mesh           the active mesh as the tool found it, with `mesh = true`.
                   Every event gets a fresh one
    state          what the function answered as its `state` last, or None
    item           the id of the active item, or None
    to_item(p)     a point of the world in the space of `mesh`
    to_world(p)    and back"""

    def __init__(self, time, action_center=None, symmetry=None, mesh=None, item=None, world=None,
                 mode=None):
        self.mesh = mesh
        self.mode = mode
        self.state = None
        self.item = item
        self._world = world
        self.time = time
        self.action_center = action_center and ActionCenter(**action_center)
        self.symmetry = symmetry and SymmetryPlane(**symmetry)

    def to_world(self, point):
        if self._world is None:
            return tuple(point)
        x, y, z, origin = (self._world[i:i + 3] for i in (0, 4, 8, 12))
        return tuple(x[i] * point[0] + y[i] * point[1] + z[i] * point[2] + origin[i]
                     for i in range(3))

    def to_item(self, point):
        if self._world is None:
            return tuple(point)
        x, y, z, origin = (self._world[i:i + 3] for i in (0, 4, 8, 12))
        away = [p - o for p, o in zip(point, origin)]
        # Cramer's rule. Operandi refuses a mesh that is squashed flat.
        size = _dot(x, _cross(y, z))
        return (_dot(away, _cross(y, z)) / size, _dot(away, _cross(z, x)) / size,
                _dot(away, _cross(x, y)) / size)


def _dot(a, b):
    return sum(p * q for p, q in zip(a, b))


def _cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


class ActionCenter:
    """Where a tool works from: a point and three unit axes."""

    def __init__(self, position, axes):
        self.position = tuple(position)
        self.axes = tuple(tuple(axis) for axis in axes)


class SymmetryPlane:
    """The points p with normal . p == offset."""

    def __init__(self, normal, offset):
        self.normal = tuple(normal)
        self.offset = offset

    def mirror(self, point):
        """`point` on the other side."""
        away = sum(n * p for n, p in zip(self.normal, point)) - self.offset
        return tuple(p - 2 * away * n for n, p in zip(self.normal, point))


def _run(function, data, *rest):
    """Calls a kit's step with the packet's mesh; its answer as a packet."""
    mesh = Mesh._read(data)
    answer = _answer(mesh, function(mesh, *rest))
    # A linked item's mesh, or one kept from an earlier run, is written out.
    return answer._write(answer._basis != 0 and answer._basis == mesh._basis)


def _answer(mesh, answer):
    """What a kit's function returned, as a Mesh."""
    if answer is None:
        return mesh
    if isinstance(answer, _Mapping):
        if "polygons" in answer:
            return Mesh(**answer)
        # The same polygons, with these values.
        for key, value in answer.items():
            mesh[key] = value
        return mesh
    if not isinstance(answer, Mesh):
        raise TypeError(f"return the mesh (or None for the one you got), not {type(answer).__name__}")
    return answer


def _run_selection(function, data, *rest):
    """Calls a kit's selection step with the packet's mesh; what it picks as
    a packet. What the function does to the mesh itself is left behind."""
    mesh = Mesh._read(data)
    element = mesh.selected_element
    count = {"point": len(mesh.points), "polygon": len(mesh.polygons)}.get(element)
    picked = _picks(function(mesh, *rest), element, count)
    answer = Mesh._read(data)
    answer.selected, answer.selected_element = picked, element
    return answer._write(answer._basis != 0, True)


def _picks(answer, element, count):
    """What a selection step returned, as numbers or pairs of points."""
    what = "pairs of points" if element == "edge" else f"{element} numbers"
    if answer is None or isinstance(answer, (Mesh, _Mapping, str)):
        raise TypeError(
            f"return the {what} it picks (an empty list for none), not {type(answer).__name__}")
    if not _is_array(answer):
        answer = list(answer)
        flags = bool(answer) and all(isinstance(value, bool) for value in answer)
    else:
        flags = answer.dtype.kind == "b"
    if not flags:
        return answer
    # One True or False for each, rather than numbers.
    if count is None or len(answer) != count:
        need = "edges are picked by their two points" if count is None else f"there are {count}"
        raise ValueError(f"{len(answer)} times True or False, but {need}")
    return [n for n, picked in enumerate(answer) if picked]


# The packets a live tool goes on from, by their number: while its values
# change, Operandi sends the mesh once.
_inputs = {}


def _forget(numbers):
    """Operandi is done with these packets."""
    for number in numbers:
        _inputs.pop(number, None)


def _input(data, number):
    """The mesh of a packet. `data` is empty for one that was sent before."""
    if data:
        _inputs[number] = data
    return Mesh._read(_inputs[number])


def _run_tool(function, data, values, seconds, tool):
    """Calls a kit's tool."""
    mesh = _input(data, tool["input"])
    told = mesh._picked()
    answer = _answer(mesh, function(mesh, values, Context(seconds, **tool["context"])))
    same = answer._basis == mesh._basis
    # Only a selection the tool made itself; Operandi follows the old one.
    picked = answer._picked() != told if same else answer.selected is not None
    return answer._write(same, picked)


def _run_weights(function, data, values, tool):
    """Calls a kit's falloff; its weights as bytes. Operandi checks them."""
    mesh = _input(data, tool["input"])
    answer = function(mesh, values, Context(None, **tool["context"]))
    if answer is None or isinstance(answer, (_Mapping, str)):
        raise TypeError(f"return a weight for every point, not {type(answer).__name__}")
    return _flat(answer, "d", 1, "weights").tobytes()


class Hit:
    """The surface under the pointer: the `item`'s id, the number of the
    `polygon` in its mesh (None on a surface that isn't that mesh as it is),
    `position` and `normal`, in the world."""

    def __init__(self, item, position, normal, polygon=None):
        self.item = item
        self.polygon = polygon
        self.position = tuple(position)
        self.normal = tuple(normal)


class Ray:
    """Where the pointer points: `origin` and `direction`, in the world."""

    def __init__(self, origin, direction):
        self.origin = tuple(origin)
        self.direction = tuple(direction)


def _point(value):
    return value and tuple(value)


class Event:
    """What an event tool hears. Points are in the world, in metres.

    kind      "start", "values", "press", "drag", "release", "move" or "key"
    position  the point that was meant: `snapped`, else the surface under the
              pointer, else `plane`. None when there is none
    snapped   where Snapping put it, with the snapping layer
    hit       the surface under the pointer (Hit), or None
    plane     where the pointer meets the work plane, or None
    ray       where the pointer points (Ray)
    screen    the pointer in the view, in points from its top left corner
    handle    the id of the drawn mark the press took hold of
    button    "left"
    key       one of the tool's `keys`
    shift, control, alt, command    whether that key is down"""

    def __init__(self, kind, position=None, snapped=None, hit=None, plane=None, ray=None,
                 screen=None, handle=None, button=None, key=None, shift=False, control=False,
                 alt=False, command=False):
        self.kind = kind
        self.position = _point(position)
        self.snapped = _point(snapped)
        self.hit = hit and Hit(**hit)
        self.plane = _point(plane)
        self.ray = ray and Ray(**ray)
        self.screen = _point(screen)
        self.handle = handle
        self.button = button
        self.key = key
        self.shift = shift
        self.control = control
        self.alt = alt
        self.command = command

    def __repr__(self):
        return f"<Event {self.kind} at {self.position}>"


def _plain(value):
    """What JSON has no word for: rows, arrays and NumPy numbers."""
    if hasattr(value, "tolist"):
        return value.tolist()
    if isinstance(value, (_MutableSequence, set, frozenset)):
        return list(value)
    raise TypeError(f"a tool can't answer with a {type(value).__name__}")


def _drawn(entry):
    """An entry of a drawing for Operandi. Only `primitive` has to be there."""
    if not isinstance(entry, _Mapping):
        raise TypeError(f"an entry of a drawing is a dictionary, not a {type(entry).__name__}")
    grabbed = entry.get("handle") is not None
    return {"space": "world_metres", "depth": "overlay", "handle": None,
            "role": "handle" if grabbed else "guide", **entry}


def _planned(entry, basis, told, meshes):
    """An entry of a plan for Operandi: its mesh goes to `meshes`."""
    if not isinstance(entry, _Mapping):
        raise TypeError(f"an entry of a plan is a dictionary, not a {type(entry).__name__}")
    if "mesh" not in entry:
        return entry
    entry = dict(entry)
    mesh = entry.pop("mesh")
    if isinstance(mesh, _Mapping):
        mesh = Mesh(**mesh)
    if not isinstance(mesh, Mesh):
        raise TypeError(f"mesh is an operandi.Mesh, not a {type(mesh).__name__}")
    # On the mesh the tool got, only what changed is sent; a new item's mesh
    # is written out.
    same = basis != 0 and mesh._basis == basis and not isinstance(entry.get("item"), str)
    picked = mesh._picked() != told if same else mesh.selected is not None
    packet = mesh._write(same, picked)
    entry["packet"] = [len(meshes), len(packet)]
    meshes += packet
    meshes += bytes(-len(meshes) % 8)
    return entry


def _run_event(function, told, data):
    """Calls an event tool. `told` is JSON; `data` is the mesh, empty for one
    that was sent before. Gives the answer's JSON and its meshes."""
    told = _json.loads(told)
    number = told["input"]
    if data:
        _inputs[number] = data
    mesh = None if number is None else Mesh._read(_inputs[number])
    basis = 0 if mesh is None else mesh._basis
    picked = None if mesh is None else mesh._picked()
    context = Context(told["seconds"], mesh=mesh, **told["context"])
    # The state is the kit's own copy: changing it changes nothing here.
    context.state = told["state"]
    answer = function(Event(**told["event"]), told["values"], context)
    if answer is None:
        answer = {}
    if not isinstance(answer, _Mapping):
        raise TypeError(f"return a dictionary (or None), not a {type(answer).__name__}")
    answer = dict(answer)
    meshes = bytearray()
    # None says nothing about values, draw or plan; as the state it is one.
    for name in ("values", "draw", "plan"):
        if answer.get(name, 0) is None:
            del answer[name]
    if "draw" in answer:
        answer["draw"] = [_drawn(entry) for entry in answer["draw"]]
    if "plan" in answer:
        answer["plan"] = [_planned(entry, basis, picked, meshes) for entry in answer["plan"]]
    return _json.dumps(answer, default=_plain, allow_nan=False), meshes
