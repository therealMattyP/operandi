# python
# Icosahedron: builds one from three golden rectangles, each Size long
# and Size x 0.618 wide, standing along X, Y and Z. Its edges are the
# rectangles' short sides. Info shows the construction instead: the
# three rectangles as faces, and the icosahedron's edges as lines.
# Rewritten from pyMop's Icosahedron preset (MIT, see Operandi's NOTICE).
# channels:
#   size: distance = 2.0  "Size"
#   info: boolean = True  "Info"
from itertools import combinations

GOLDEN = (1 + 5 ** 0.5) / 2.0


def rotate(v, n):
    """The vector's components moved round by n places."""
    v = list(v)
    return v[-n:] + v[:-n] if n else v


def close(*values):
    """Whether all values lie within 0.001 of each other."""
    return max(abs(a - b) for a, b in combinations(values, 2)) <= 0.001


def dist(a, b):
    return sum((x - y) ** 2 for x, y in zip(a, b)) ** 0.5


def run(mesh, channels):
    size = channels["size"]
    short = size * (GOLDEN - 1)
    corner = (size * 0.5, short * 0.5, 0.0)
    signs = [(-1, 1, 0), (1, 1, 0), (1, -1, 0), (-1, -1, 0)]
    out = Mesh()
    points = []
    for axis in range(3):
        v = rotate(corner, axis)
        first = len(out.points)
        for s in signs:
            s = rotate(s, axis)
            p = tuple(a * b for a, b in zip(s, v))
            points.append(p)
            out.add_point(p)
        if channels["info"]:
            # Wound so its front faces the positive axis it lies across.
            out.add_polygon(list(range(first + 3, first - 1, -1)))
    if channels["info"]:
        for i, j in combinations(range(len(points)), 2):
            if close(dist(points[i], points[j]), short):
                out.add_polygon([i, j], kind="line")
        return out
    for i, j, k in combinations(range(len(points)), 3):
        a, b, c = points[i], points[j], points[k]
        if close(dist(a, b), dist(b, c), dist(c, a), short):
            # Wind it so its front faces out from the centre.
            u = [y - x for x, y in zip(a, b)]
            w = [y - x for x, y in zip(a, c)]
            n = (u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0])
            centre = [(x + y + z) / 3 for x, y, z in zip(a, b, c)]
            facing_out = sum(x * y for x, y in zip(n, centre)) > 0
            out.add_polygon([i, j, k] if facing_out else [i, k, j])
    return out
