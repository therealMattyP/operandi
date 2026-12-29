# python
# Recaman's Sequence: draws the first Iterations numbers of Recaman's
# sequence as half-circle curves along X, one metre per step. Each step
# goes back by n when that lands on a new positive number, otherwise
# forward by n; forward arcs bow up (+Y), backward arcs down. Every arc
# has Subdivisions segments. The mesh below stays.
# Rewritten from pyMop's Recamans Sequence preset (MIT, see Operandi's NOTICE).
# channels:
#   iterations: integer = 50  "Iterations"
#   subdivisions: integer = 64  "Subdivisions"
import math


def sequence(count):
    seq = [0]
    seen = {0}
    for n in range(1, count + 1):
        a = seq[-1] - n
        if a <= 0 or a in seen:
            a = seq[-1] + n
        seq.append(a)
        seen.add(a)
    return seq


def run(mesh, channels):
    steps = max(0, channels["iterations"])
    segments = max(1, channels["subdivisions"])
    out = mesh.copy()
    prev = 0
    for a in sequence(steps):
        if a > 0:
            # A forward step's radius is positive, a backward one's
            # negative: that flips the arc to the other side of the axis.
            rad = (a - prev) * 0.5
            cx = a - rad
            arc = []
            for s in range(segments + 1):
                angle = math.pi * s / segments
                arc.append(out.add_point(cx + math.cos(angle) * rad, math.sin(angle) * rad, 0.0))
            out.add_polygon(arc, kind="curve")
        prev = a
    return out
