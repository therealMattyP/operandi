# python
# Jiggle Follow: the middle of the mesh lags behind the item's own motion
# and wobbles back, like soft flesh on a moving bone. A damped spring
# chases the mesh's centre; it carries on from the frame before (state)
# while playing, and is run over the history window again after a jump.
# Ends along the item's Y stay put; the middle moves most.
# channels:
#   amount: percent = 1.0  "Amount"
#   frequency: float = 3.0  "Wobbles per Second"
#   damping: percent = 0.3  "Damping"
# history: 1.0
import math

SUBSTEPS = 8


def spring(pos, vel, a, b, dt, omega, zeta):
    """Runs the spring one frame while its target moves from a to b."""
    h = dt / SUBSTEPS
    pos, vel = list(pos), list(vel)
    for s in range(1, SUBSTEPS + 1):
        f = s / SUBSTEPS
        for i in range(3):
            target = a[i] + (b[i] - a[i]) * f
            vel[i] += (-omega * omega * (pos[i] - target) - 2 * zeta * omega * vel[i]) * h
            pos[i] += vel[i] * h
    return pos, vel


def run(mesh, channels):
    if not mesh.points or history.fps <= 0:
        return None
    ys = [p[1] for p in mesh.points]
    lo, hi = min(ys), max(ys)
    centre = tuple(
        (min(p[i] for p in mesh.points) + max(p[i] for p in mesh.points)) / 2 for i in range(3)
    )
    # Where the centre was in the world at each frame of the window.
    targets = [pose.transform(centre) for pose in history.self]
    omega = 2 * math.pi * max(0.01, channels["frequency"])
    zeta = max(0.0, channels["damping"])
    dt = 1.0 / history.fps
    if state_reset or len(targets) < 2:
        # No frame before this one: run the spring over the window.
        pos, vel = list(targets[0]), [0.0, 0.0, 0.0]
        for a, b in zip(targets, targets[1:]):
            pos, vel = spring(pos, vel, a, b, dt, omega, zeta)
    else:
        pos, vel = spring(state["pos"], state["vel"], targets[-2], targets[-1], dt, omega, zeta)
    state["pos"], state["vel"] = pos, vel
    # The lag, in the item's own space.
    lagged = history.self[-1].inverse_transform(pos)
    offset = [lagged[i] - centre[i] for i in range(3)]
    amount = channels["amount"]
    span = hi - lo
    out = []
    for x, y, z in mesh.points:
        w = math.sin(math.pi * (y - lo) / span) if span > 1e-9 else 1.0
        k = amount * w
        out.append((x + offset[0] * k, y + offset[1] * k, z + offset[2] * k))
    mesh.points = out
