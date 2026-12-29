"""Box Falloff: a weight from 0 to 1 for every point, from where it is in a
box. Operandi shows the values and the handles, and calls this again when one
of them changes."""


def reach(distance, size):
    """How far out a point is along one axis: 1 at the side of the box."""
    if size > 0.0:
        return abs(distance) / size
    return 0.0 if distance == 0.0 else 2.0


def box(mesh, values, context):
    cx, cy, cz = values["centerX"], values["centerY"], values["centerZ"]
    sx, sy, sz = values["sizeX"], values["sizeY"], values["sizeZ"]
    # At 0 the box has a hard edge.
    soft = min(max(values["soft"], 0.0), 1.0)
    weights = []
    for x, y, z in mesh.points:
        out = max(reach(x - cx, sx), reach(y - cy, sy), reach(z - cz, sz))
        if out > 1.0:
            weights.append(0.0)
        elif soft == 0.0:
            weights.append(1.0)
        else:
            weights.append(min((1.0 - out) / soft, 1.0))
    return weights
