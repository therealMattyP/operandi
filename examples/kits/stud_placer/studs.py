"""Stud Placer: a tool that reacts to clicks. Operandi calls `place` for
every press, drag, release and key, and for a changed value. Each time it
answers with everything the tool made since it started, so it never has to
take anything back: Undo, Drop and Cancel are Operandi's."""
import math

import operandi

# In metres. A stud with no width would be a mesh of bad polygons.
THINNEST = 0.0001


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def unit(a):
    length = math.sqrt(sum(p * p for p in a))
    return tuple(p / length for p in a)


def add_stud(mesh, stud, size, height):
    """A box standing on the surface at the stud's place."""
    at, up = stud["at"], stud["up"]
    side = unit(cross(up, (1, 0, 0) if abs(up[0]) < 0.9 else (0, 0, 1)))
    across = cross(up, side)
    corners = []
    for lift in (0.0, height):
        for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            corners.append(mesh.add_point([
                at[i] + (side[i] * a + across[i] * b) * size / 2 + up[i] * lift
                for i in range(3)
            ]))
    low, high = corners[:4], corners[4:]
    # Seen from outside, a polygon's corners go round anticlockwise.
    mesh.add_polygon(low[::-1])
    mesh.add_polygon(high)
    for n in range(4):
        m = (n + 1) % 4
        mesh.add_polygon((low[n], low[m], high[m], high[n]))


def place(event, values, context):
    # What this function answered as "state" last, so nothing has to be kept
    # in the kit: after an Undo it is the older one.
    state = context.state or {"studs": [], "held": None}
    studs = state["studs"]

    if event.kind == "press":
        if event.handle is not None:
            state["held"] = event.handle
        elif event.position is not None:
            state["held"] = len(studs)
            studs.append({"at": event.position, "up": (0, 1, 0)})
    if event.kind in ("press", "drag") and state["held"] is not None:
        if event.position is not None:
            studs[state["held"]] = {
                "at": event.position,
                "up": event.hit.normal if event.hit else (0, 1, 0),
            }
    if event.kind == "key" and studs:
        studs.pop()
    if event.kind == "release":
        # Nothing moved since the last drag.
        return None

    mesh = operandi.Mesh()
    for stud in studs:
        add_stud(mesh, stud, max(values["size"], THINNEST), values["height"])
    return {
        "state": state,
        "draw": [
            {"handle": n, "primitive": {"kind": "point", "position": stud["at"]}}
            for n, stud in enumerate(studs)
        ],
        "plan": [
            {"kind": "item", "key": "studs", "type": "mesh", "name": "Studs"},
            {"kind": "mesh", "key": "shape", "item": "studs", "mesh": mesh},
        ] if studs else [],
    }
