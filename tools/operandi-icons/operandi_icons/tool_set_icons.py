"""Tool set buttons on the mode bar (Model, UV, Brush, Setup, Animation,
Workbench, Game), in place of their text labels (Jason, 2026-12-18).

Jason asked for flat, simple, single-shape glyphs for these buttons only,
an exception to "every new icon comes from the icon studio". Each glyph is
one solid silhouette in the light `top` tone, so the app tints it with the
button's text colour (`icons::paint_in`), like the list glyphs (N16).
Parts are told apart by gaps, never by a second tone. Original Operandi
designs drawn from what each set is for.
"""

from math import asin, atan2, cos, hypot, pi, sin, sqrt

from .conventions import Point
from .primitives import Canvas

TONE = "top"
# The gap between a glyph's parts, in canvas units before fitting: wide
# enough to stay open at 16 px.
GAP = 1.0


def _area(points: list[Point]) -> float:
    return sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1)
               in zip(points, points[1:] + points[:1])) / 2


def _wound(points: list[Point], positive: bool) -> list[Point]:
    """`points` in the winding whose signed area has the sign asked for."""
    return points if (_area(points) > 0) == positive else points[::-1]


def _with_holes(outer: list[Point], holes: list[list[Point]]) -> list[Point]:
    """One polygon: `outer` with each hole joined in by a zero-width seam and
    wound the other way, so the SVG's nonzero fill leaves the holes open."""
    outer = _wound(outer, True)
    shape = list(outer)
    for hole in holes:
        hole = _wound(hole, False)
        shape += [outer[0], *hole, hole[0]]
    return shape + [outer[0]]


def _circle(center: Point, radius: float, samples: int = 36) -> list[Point]:
    cx, cy = center
    return [(cx + radius * cos(2 * pi * i / samples), cy + radius * sin(2 * pi * i / samples))
            for i in range(samples)]


def _inset(points: list[Point], distance: float) -> list[Point]:
    """A convex polygon with every side moved `distance` inward."""
    points = _wound(points, True)
    lines = []
    for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1]):
        dx, dy = x1 - x0, y1 - y0
        length = hypot(dx, dy)
        # Positive area in y-down canvas space: inward is (-dy, dx).
        nx, ny = -dy / length, dx / length
        lines.append(((x0 + nx * distance, y0 + ny * distance), (dx, dy)))
    out = []
    for (p, d), (q, e) in zip([lines[-1]] + lines[:-1], lines):
        cross = d[0] * e[1] - d[1] * e[0]
        t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / cross
        out.append((p[0] + d[0] * t, p[1] + d[1] * t))
    return out


def _along(origin: Point, angle: float, shape: list[tuple[float, float]]) -> list[Point]:
    """`shape`, drawn along a u axis and across a v axis, laid at `origin`
    with u pointing at `angle` (radians, y down)."""
    c, s = cos(angle), sin(angle)
    return [(origin[0] + u * c - v * s, origin[1] + u * s + v * c) for u, v in shape]


def _closed_spline(keys: list[Point], steps: int = 8) -> list[Point]:
    """A smooth closed outline through `keys` (Catmull-Rom)."""
    out = []
    count = len(keys)
    for i in range(count):
        p0, p1, p2, p3 = (keys[(i + k) % count] for k in (-1, 0, 1, 2))
        for step in range(steps):
            t = step / steps
            out.append(tuple(
                0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t
                       + (3 * b - a - 3 * c + d) * t ** 3)
                for a, b, c, d in zip(p0, p1, p2, p3)))
    return out


def model_set(canvas: Canvas):
    """Model: a cube seen from above a corner, its three faces parted by
    thin gaps."""
    half = sqrt(3) / 2 * 14
    top, bottom, centre = (16, 2), (16, 30), (16, 16)
    upper_left, upper_right = (16 - half, 9), (16 + half, 9)
    lower_left, lower_right = (16 - half, 23), (16 + half, 23)
    for face in ([top, upper_right, centre, upper_left],
                 [upper_left, centre, bottom, lower_left],
                 [centre, upper_right, lower_right, bottom]):
        canvas.face(_inset(face, GAP / 2), TONE)


def uv_set(canvas: Canvas):
    """UV: a cube unfolded flat, six squares in a cross."""
    size, step = 6.5, 6.5 + GAP * 1.5
    for column, row in ((1, 0), (0, 1), (1, 1), (2, 1), (3, 1), (1, 2)):
        x, y = column * step, row * step
        canvas.face([(x, y), (x + size, y), (x + size, y + size), (x, y + size)], TONE)


def brush_set(canvas: Canvas):
    """Brush: a round brush, tip down at the lower left: bristles, a
    ferrule and a tapering handle."""
    angle = -pi / 4
    origin = (0, 0)
    steps = 14
    # Bristles: a teardrop from the tip to the ferrule.
    bristle_length, bristle_half = 10.0, 3.6
    side = [(bristle_length * t, bristle_half * sin(pi / 2 * t) ** 0.6)
            for t in (i / steps for i in range(steps + 1))]
    bristles = side + [(u, -v) for u, v in reversed(side[1:])]
    ferrule_start = bristle_length + GAP
    ferrule = [(ferrule_start, -3.1), (ferrule_start + 4.5, -2.6),
               (ferrule_start + 4.5, 2.6), (ferrule_start, 3.1)]
    handle_start = ferrule_start + 4.5 + GAP
    handle_end = handle_start + 14
    end_cap = [(handle_end + 1.6 * cos(a), 1.6 * sin(a))
               for a in (-pi / 2 + pi * i / 10 for i in range(11))]
    handle = [(handle_start, -2.4)] + end_cap + [(handle_start, 2.4)]
    for part in (bristles, ferrule, handle):
        canvas.face(_along(origin, angle, part), TONE)


def setup_set(canvas: Canvas):
    """Setup: a bone, a bar with two round knobs at each end, lying
    diagonally."""
    angle = -pi / 4
    length, bar_half, knob = 22.0, 2.6, 3.4
    # Each end's two knobs sit either side of the bar, overlapping it.
    offset = knob * 0.82
    canvas.face(_along((0, 0), angle, [(0, -bar_half), (length, -bar_half),
                                        (length, bar_half), (0, bar_half)]), TONE)
    for u in (0.0, length):
        for v in (-offset, offset):
            canvas.face(_along((0, 0), angle, _circle((u, v), knob)), TONE)


def animation_set(canvas: Canvas):
    """Animation: a stopwatch, a ring with a crown on top and one hand."""
    centre, outer, inner = (16, 18), 12.0, 9.2
    canvas.face(_with_holes(_circle(centre, outer, 48), [_circle(centre, inner, 48)]), TONE)
    crown_half, crown_gap, crown_height = 2.6, GAP, 2.6
    crown_bottom = centre[1] - outer - crown_gap
    canvas.face([(16 - crown_half, crown_bottom - crown_height),
                 (16 + crown_half, crown_bottom - crown_height),
                 (16 + crown_half, crown_bottom), (16 - crown_half, crown_bottom)], TONE)
    hand = [(-1.6, -1.6), (6.4, -1.1), (6.4, 1.1), (-1.6, 1.6)]
    canvas.face(_along(centre, -pi / 3, hand), TONE)
    canvas.face(_circle(centre, 2.2, 20), TONE)


def workbench_set(canvas: Canvas):
    """Workbench: an open-ended wrench, head at the upper left."""
    angle = pi / 4
    head_centre = (7, 7)
    radius, slot_half, slot_depth = 6.6, 2.6, 0.6
    rim = asin(slot_half / radius)
    steps = 30
    start, end = -pi + rim, pi - rim
    arc = [(radius * cos(a), radius * sin(a))
           for a in (start + (end - start) * i / steps for i in range(steps + 1))]
    # The arc skips the far side, where the slot opens away from the handle.
    head = arc + [(-slot_depth, slot_half), (-slot_depth, -slot_half)]
    handle_start, handle_end, handle_half = radius - 0.6, 24.0, 2.3
    end_cap = [(handle_end + handle_half * cos(a), handle_half * sin(a))
               for a in (-pi / 2 + pi * i / 10 for i in range(11))]
    handle = [(handle_start, -handle_half)] + end_cap + [(handle_start, handle_half)]
    canvas.face(_along(head_centre, angle, head), TONE)
    canvas.face(_along(head_centre, angle, handle), TONE)


def _plus(center: Point, arm: float, half: float) -> list[Point]:
    x, y = center
    return [(x - half, y - arm), (x + half, y - arm), (x + half, y - half),
            (x + arm, y - half), (x + arm, y + half), (x + half, y + half),
            (x + half, y + arm), (x - half, y + arm), (x - half, y + half),
            (x - arm, y + half), (x - arm, y - half), (x - half, y - half)]


def game_set(canvas: Canvas):
    """Game: a game controller with a cross pad and two buttons cut out."""
    keys = [(9, 8), (23, 8), (27.5, 9.5), (29.5, 15), (30.5, 22), (29, 26),
            (25.5, 26), (21.5, 20.5), (16, 20), (10.5, 20.5), (6.5, 26),
            (3, 26), (1.5, 22), (2.5, 15), (4.5, 9.5)]
    body = _closed_spline(keys)
    holes = [_plus((9.5, 14.5), 3.6, 1.2),
             _circle((21.5, 13), 1.6, 16), _circle((24.8, 16.2), 1.6, 16)]
    canvas.face(_with_holes(body, holes), TONE)


TOOL_SET_ICONS = {
    "tool-set-model": (model_set, "Model", "A cube with its three faces parted by gaps: the Model tool set; tinted by the app."),
    "tool-set-uv": (uv_set, "UV", "A cube unfolded flat into a cross of six squares: the UV tool set; tinted by the app."),
    "tool-set-brush": (brush_set, "Brush", "A round brush with bristles, a ferrule and a handle: the Brush tool set; tinted by the app."),
    "tool-set-setup": (setup_set, "Setup", "A bone with two round knobs at each end: the Setup tool set; tinted by the app."),
    "tool-set-animation": (animation_set, "Animation", "A stopwatch with a crown and one hand: the Animation tool set; tinted by the app."),
    "tool-set-workbench": (workbench_set, "Workbench", "An open-ended wrench: the Workbench tool set; tinted by the app."),
    "tool-set-game": (game_set, "Game", "A game controller with a cross pad and two buttons: the Game tool set; tinted by the app."),
}
