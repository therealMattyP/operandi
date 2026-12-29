"""Same Way: selects the edges that run the same way as the ones picked.
One rule, `running_with`, used twice: `step` is a selection in the Mesh
Stack, `click` is a tool that does it where you click."""
import math


def edges_of(mesh):
    """Every edge once, as its two point numbers, the lower one first."""
    found = {}
    for corners in mesh.polygons:
        corners = list(corners)
        for a, b in zip(corners, corners[1:] + corners[:1]):
            found[min(a, b), max(a, b)] = None
    return list(found)


def way(mesh, edge):
    """The way an edge runs, one long, or None for an edge with no length."""
    a, b = (mesh.points[point] for point in edge)
    along = [q - p for p, q in zip(a, b)]
    length = math.sqrt(sum(d * d for d in along))
    return tuple(d / length for d in along) if length else None


def running_with(mesh, picked, angle):
    """The edges within `angle` of the way one of `picked` runs."""
    ways = {way(mesh, edge) for edge in picked} - {None}
    # An edge has no front or back, so the sign doesn't count. The margin is
    # for rounding, so that 0 degrees still finds the parallel ones.
    least = math.cos(angle) - 1e-9
    result = []
    for edge in edges_of(mesh):
        own = way(mesh, edge)
        if own and any(abs(sum(p * q for p, q in zip(own, w))) >= least for w in ways):
            result.append(edge)
    return result


def step(mesh, values, context):
    # `mesh.selected` is what the selections below this one pick.
    return running_with(mesh, mesh.selected, values["angle"])


def distance(point, a, b):
    """How far `point` is from the edge between `a` and `b`."""
    along = [q - p for p, q in zip(a, b)]
    size = sum(d * d for d in along)
    part = sum((p - s) * d for p, s, d in zip(point, a, along)) / size if size else 0
    part = min(max(part, 0), 1)
    return math.dist(point, [s + d * part for s, d in zip(a, along)])


def nearest_edge(mesh, polygon, point):
    corners = list(mesh.polygons[polygon])
    sides = zip(corners, corners[1:] + corners[:1])
    return min(sides, key=lambda side: distance(point, *(mesh.points[p] for p in side)))


def click(event, values, context):
    # The edges clicked so far. After an Undo it is the shorter list again.
    picked = context.state or []
    hit = event.hit
    if event.kind == "press":
        if hit is None or hit.item != context.item or hit.polygon is None:
            return None
        edge = nearest_edge(context.mesh, hit.polygon, context.to_item(hit.position))
        picked = picked + [edge] if event.shift else [edge]
    elif event.kind != "values":
        return None
    if not picked:
        return None
    edges = running_with(context.mesh, picked, values["angle"])
    return {"state": picked, "plan": [{"kind": "select", "key": "edges", "edges": edges}]}
