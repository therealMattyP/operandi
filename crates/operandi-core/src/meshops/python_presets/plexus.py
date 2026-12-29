# python
# Plexus: a point on every particle of the point sources under Inputs (a
# Particles item, or a mesh that is only points), with lines between
# particles closer than Distance. Each point takes at most Limit lines;
# Seed shuffles which pairs are tried first. The mesh below stays.
# Rewritten from pyMop's Plexus preset (MIT, see Operandi's NOTICE).
# channels:
#   seed: float = 255.0  "Seed"
#   dist: distance = 0.3  "Distance"
#   count: integer = 3  "Limit"
import random


def run(mesh, channels):
    out = mesh.copy()
    verts, where = [], []
    for system in particles:
        for p in system:
            verts.append(out.add_point(p["pos"]))
            where.append(p["pos"])
    if not verts:
        print("Link a Particles item, or a mesh of points, under Inputs")
        return out
    limit, reach = channels["count"], channels["dist"]
    links = {v: 0 for v in verts}
    pairs = list(zip(verts, where))
    random.Random(channels["seed"]).shuffle(pairs)
    verts, where = zip(*pairs)
    for i, vert in enumerate(verts):
        made = 0
        if links[vert] > limit:
            continue
        for s, other in enumerate(verts):
            if made < limit and vert != other and links[other] < limit:
                d = sum((a - b) ** 2 for a, b in zip(where[i], where[s])) ** 0.5
                if d <= reach:
                    out.add_polygon([vert, other], kind="line")
                    links[vert] += 1
                    links[other] += 1
                    made += 1
    return out
