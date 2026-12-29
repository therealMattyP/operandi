"""Panel Press: one function that is a modeling tool, a Mesh Stack step and
something scripts can run. It gets a mesh, the values and the context, and
changes the mesh. Operandi does the rest."""
import math


def add(a, b, scale=1.0):
    return tuple(p + q * scale for p, q in zip(a, b))


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def dot(a, b):
    return sum(p * q for p, q in zip(a, b))


def unit(a):
    length = math.sqrt(dot(a, a))
    return tuple(p / length for p in a) if length > 1e-12 else (0.0, 0.0, 0.0)


def facing(corners):
    """The direction a polygon faces."""
    normal = (0.0, 0.0, 0.0)
    for a, b in zip(corners, corners[1:] + corners[:1]):
        normal = add(normal, cross(a, b))
    return unit(normal)


def inset(corners, normal, width):
    """The corners moved in, so that every edge moves by `width`."""
    count = len(corners)
    inward = [
        unit(cross(normal, add(corners[(n + 1) % count], corners[n], -1.0)))
        for n in range(count)
    ]
    moved = []
    for n, corner in enumerate(corners):
        before, after = inward[n - 1], inward[n]
        reach = width / max(1.0 + dot(before, after), 0.1)
        moved.append(add(add(corner, before, reach), after, reach))
    return moved


def turned(corners, normal, angle):
    """The corners turned about their middle."""
    middle = tuple(sum(axis) / len(corners) for axis in zip(*corners))
    cos, sin = math.cos(angle), math.sin(angle)
    moved = []
    for corner in corners:
        arm = add(corner, middle, -1.0)
        along = tuple(n * dot(arm, normal) for n in normal)
        flat = add(arm, along, -1.0)
        turn = add(tuple(p * cos for p in flat), cross(normal, flat), sin)
        moved.append(add(add(middle, along), turn))
    return moved


def press(mesh, values, context):
    chosen = mesh.selected
    if chosen is None:
        chosen = range(len(mesh.polygons))
    for polygon in list(chosen):
        outer = list(mesh.polygons[polygon])
        corners = [mesh.points[point] for point in outer]
        normal = facing(corners)
        if len(outer) < 3 or normal == (0.0, 0.0, 0.0):
            continue
        weight = 1.0
        if mesh.falloff is not None:
            weight = sum(mesh.falloff[point] for point in outer) / len(outer)
        width, depth, turn = (values[k] * weight for k in ("width", "depth", "turn"))
        # The tool starts at zero, where the border would have no area.
        if width == depth == turn == 0.0:
            continue
        made = turned(inset(corners, normal, width), normal, turn)
        made = [add(corner, normal, depth) for corner in made]
        inner = [mesh.add_point(corner) for corner in made]
        material = values["border"].strip() or mesh.materials[polygon]
        for n in range(len(outer)):
            m = (n + 1) % len(outer)
            mesh.add_polygon((outer[n], outer[m], inner[m], inner[n]), material)
        # The polygon itself becomes the middle, so it keeps its material,
        # its UVs and its place in the selection.
        mesh.polygons[polygon] = inner
