"""Mesh Toys: two mesh operations. Each function gets plain data and
returns plain data; it must not call Operandi."""
import math


def ripple(mesh, values, time):
    """Waves spreading out from the item's center. Moves points only."""
    height = values["height"]
    length = max(values["length"], 1e-6)
    points = []
    for x, y, z in mesh["points"]:
        phase = math.hypot(x, z) / length - values["speed"] * time
        points.append((x, y + height * math.sin(2 * math.pi * phase), z))
    return {"points": points, "polygons": mesh["polygons"]}


def spikes(mesh, values, time):
    """Replaces each picked polygon with a pyramid."""
    points = list(mesh["points"])
    picked = mesh["selection"]
    chosen = set(range(len(mesh["polygons"])) if picked is None else picked)
    polygons = []
    for index, polygon in enumerate(mesh["polygons"]):
        if index not in chosen:
            polygons.append(polygon)
            continue
        corners = [points[p] for p in polygon]
        center = [sum(axis) / len(corners) for axis in zip(*corners)]
        up = normal(corners)
        tip = len(points)
        points.append(tuple(c + n * values["height"] for c, n in zip(center, up)))
        for a, b in zip(polygon, polygon[1:] + polygon[:1]):
            polygons.append([a, b, tip])
    return {"points": points, "polygons": polygons}


def normal(corners):
    """The direction a polygon faces, as a vector of length 1."""
    x = y = z = 0.0
    for (ax, ay, az), (bx, by, bz) in zip(corners, corners[1:] + corners[:1]):
        x += (ay - by) * (az + bz)
        y += (az - bz) * (ax + bx)
        z += (ax - bx) * (ay + by)
    size = math.sqrt(x * x + y * y + z * z) or 1.0
    return (x / size, y / size, z / size)
