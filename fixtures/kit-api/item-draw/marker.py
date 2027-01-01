"""An item that draws a ring with spokes, a dashed square, its name and a
shaded pyramid in the middle.

Each call gets the item's values and returns its whole drawing. Points are
in the item's own space ("item_metres"): Operandi places them with the
item, so moving it never calls this again.
"""

import math

# The dashed outline's own colour instead of the theme's guide colour.
ORANGE = [1.0, 0.5, 0.0]


def mark(depth, role, primitive, color=None):
    out = {"space": "item_metres", "depth": depth, "role": role, "primitive": primitive}
    if color is not None:
        out["color"] = color  # sRGB, 0 to 1; the selection colour still wins
    return out


def draw_marker(arguments):
    values = arguments["values"]
    radius = values["radius"]
    spokes = values["spokes"]
    out = [
        mark("tested", "guide", {
            "kind": "ring", "center": [0, 0, 0], "normal": [0, 1, 0], "radius": radius,
        }),
        mark("tested", "handle", {"kind": "point", "position": [0, 0, 0]}),
        mark("overlay", "text", {
            "kind": "label", "position": [radius, 0, 0], "text": arguments["name"],
        }),
    ]
    for index in range(spokes):
        angle = 2 * math.pi * index / spokes
        out.append(mark("tested", "guide", {
            "kind": "line",
            "start": [0, 0, 0],
            "end": [radius * math.cos(angle), 0, radius * math.sin(angle)],
        }))
    if values["outline"]:
        out.append(mark("tested", "guide", {
            "kind": "polyline",
            "points": [[-radius, 0, -radius], [radius, 0, -radius],
                       [radius, 0, radius], [-radius, 0, radius]],
            "closed": True,
            "dashed": True,
        }, color=ORANGE))
    if values.get("solid", False):
        out.append(pyramid(radius / 4))
    if values.get("surface", False):
        out.append(sphere(radius / 2, arguments.get("shaders", [])))
    return out


SPHERE = """
fn kit_map(p: vec3<f32>) -> vec4<f32> {
  return vec4<f32>(length(p) - kit_params[0].x, kit_params[0].y, kit_params[0].z, kit_params[0].w);
}
fn kit_dist(p: vec3<f32>) -> f32 { return kit_map(p).x; }
"""


def sphere(radius, held):
    """A ray marched sphere: WGSL distance functions in the item's space,
    reading its numbers (radius, then linear RGB) from kit_params. The text
    is left out once Operandi holds it under its id; the numbers travel as
    bulk data."""
    surface = {
        "kind": "sdf",
        "shader_id": "sphere",
        "params": [radius, 0.9, 0.3, 0.1],
        "bounds": [[-radius] * 3, [radius] * 3],
    }
    if "sphere" not in held:
        surface["shader"] = SPHERE
    return mark("tested", "guide", surface)


def pyramid(size):
    """A shaded four-sided pyramid standing on the item's origin: a preview
    mesh, coloured per point (sRGB, 0 to 1)."""
    points = [[-size, 0, -size], [size, 0, -size], [size, 0, size], [-size, 0, size],
              [0, 2 * size, 0]]
    triangles = [[0, 1, 2], [0, 2, 3], [0, 4, 1], [1, 4, 2], [2, 4, 3], [3, 4, 0]]
    colors = [[0.2, 0.4, 0.9]] * 4 + [[0.9, 0.9, 1.0]]
    return mark("tested", "guide", {
        "kind": "mesh", "points": points, "triangles": triangles, "colors": colors,
    })
