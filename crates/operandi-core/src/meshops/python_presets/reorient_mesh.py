# python
# ReOrient Mesh: turns and moves the mesh so that three of its points
# lie flat: Vert B at the centre, Vert A along +X, Vert C on the +Z side,
# and the box round the three centred on the origin. Use it to put a
# scanned or imported part square to the axes. Only the selected
# polygons' points move when the op's Selection picks some. Flip turns it
# upside down (C and A swap roles).
# Rewritten from pyMop's ReOrient Mesh preset (MIT, see Operandi's NOTICE).
# channels:
#   vert_a: integer = 0  "Vert A"
#   vert_b: integer = 1  "Vert B"
#   vert_c: integer = 2  "Vert C"
#   flip: boolean = False  "Flip"
import math


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(v):
    n = math.sqrt(dot(v, v))
    return None if n < 1e-12 else (v[0] / n, v[1] / n, v[2] / n)


def run(mesh, channels):
    ids = [channels["vert_a"], channels["vert_b"], channels["vert_c"]]
    count = len(mesh.points)
    bad = [i for i in ids if not 0 <= i < count]
    if bad or len(set(ids)) < 3:
        print("Vert A, B and C must be three different points (0 to %d)" % (count - 1))
        return None
    if channels["flip"]:
        ids.reverse()
    a, b, c = (mesh.points[i] for i in ids)
    x = unit(sub(a, b))
    z = unit(tuple(v - dot(sub(c, b), x) * w for v, w in zip(sub(c, b), x))) if x else None
    if not z:
        print("Vert A, B and C lie on one line")
        return None
    y = cross(z, x)
    def place(p):
        d = sub(p, b)
        return (dot(d, x), dot(d, y), dot(d, z))
    corners = [place(p) for p in (a, b, c)]
    mid = tuple((min(q[k] for q in corners) + max(q[k] for q in corners)) / 2 for k in range(3))
    moving = range(count) if mesh.selected is None else {p for i in mesh.selected for p in mesh.polygons[i]}
    for i in moving:
        q = place(mesh.points[i])
        mesh.points[i] = (q[0] - mid[0], q[1] - mid[1], q[2] - mid[2])
    return mesh
