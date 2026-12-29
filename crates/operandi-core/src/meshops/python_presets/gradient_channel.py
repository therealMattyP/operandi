# python
# Gradient Channel: lifts each point by a gradient of its distance from
# the item's centre. Lift maps the distance (in metres) to a value; the
# new height is (value + 1 + height) x Multiplier. Edit the Lift curve's
# keys in Properties.
# Rewritten from pyMop's Gradient Channel preset (MIT, see Operandi's NOTICE).
# channels:
#   lift: gradient = [(0.0, 0.0), (1.0, 1.0)]  "Lift"
#   multiplier: float = 0.1  "Multiplier"


def run(mesh, channels):
    lift, k = channels["lift"], channels["multiplier"]
    out = []
    for x, y, z in mesh.points:
        d = (x * x + y * y + z * z) ** 0.5
        out.append((x, (lift(d) + 1.0 + y) * k, z))
    mesh.points = out
    return mesh
