# python
# Spin Edge: turns the edge between two selected polygons, as if it were
# hinged: the two polygons' outline stays, and the edge across it moves
# Spin points round. Select pairs of neighbouring polygons with the op's
# Selection; each edge two of them share is spun, one after another.
# Flip turns both polygons round afterwards. UVs follow their points.
# Rewritten from pyMop's Spin Edge preset (MIT, see Operandi's NOTICE).
# channels:
#   spin: integer = 1  "Spin"
#   flip: boolean = False  "Flip"


def turned(lst, n):
    n %= len(lst)
    return lst[n:] + lst[:n]


def from_edge(poly, s, e):
    """poly's points starting at s and ending at e, round its outline."""
    p = turned(poly, poly.index(s))
    if p[1] == e:
        p = p[::-1]
        p = turned(p, p.index(s))
    return p


def run(mesh, channels):
    picked = sorted(mesh.selected or [])
    if len(picked) < 2:
        print("Select two neighbouring polygons (the op's Selection)")
        return None
    edges = []
    for n, a in enumerate(picked):
        for b in picked[n + 1:]:
            shared = set(mesh.polygons[a]) & set(mesh.polygons[b])
            if len(shared) == 2:
                edges.append((a, b, tuple(shared)))
    spun = 0
    for a, b, (s, e) in edges:
        pa, pb = mesh.polygons[a], mesh.polygons[b]
        # The edge may have moved with an earlier spin.
        if not ({s, e} <= set(pa) and {s, e} <= set(pb)):
            continue
        if (pa.index(s) - pa.index(e)) % len(pa) not in (1, len(pa) - 1):
            continue
        uv = {}
        for name, polys in mesh.uvs.items():
            for i in (a, b):
                if polys[i] is not None:
                    uv.setdefault(name, {}).update(zip(mesh.polygons[i], polys[i]))
        ra, rb = from_edge(pa, s, e), from_edge(pb, s, e)
        if ra[0] == rb[0]:
            rb = rb[::-1]
        ring = ra + rb[1:-1]
        ring = turned(ring, channels["spin"])
        ring.append(ring[0])
        na, nb = ring[:len(ra)], ring[len(ra) - 1:]
        if channels["flip"]:
            na, nb = na[::-1], nb[::-1]
        mesh.polygons[a], mesh.polygons[b] = na, nb
        for name, polys in mesh.uvs.items():
            m = uv.get(name)
            for i, poly in ((a, na), (b, nb)):
                polys[i] = [m[p] for p in poly] if m and all(p in m for p in poly) else None
        spun += 1
    if not spun:
        print("The selected polygons share no edge")
        return None
    # Spun edges keep no crease: they are other edges now.
    mesh.creases = {k: w for k, w in mesh.creases.items()
                    if not any(set(k) == {s, e} for _a, _b, (s, e) in edges)}
    return mesh
