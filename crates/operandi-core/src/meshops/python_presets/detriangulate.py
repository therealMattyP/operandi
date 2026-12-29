# python
# Detriangulate: joins pairs of triangles that share an edge back into
# quads, by removing the edge between them. It works through the
# selected triangles (all of them when the op's Selection picks none) in
# polygon order: each joins the neighbour across its longest edge, when
# that edge is the neighbour's longest too (the diagonal a quad was cut
# along). A triangulated grid becomes quads again. UVs, parts and
# materials of the first triangle of each pair carry over.
# Rewritten from pyMop's Detriangulate preset (MIT, see Operandi's NOTICE).
# channels:
#   join: boolean = True  "Join"


def corners_of(mesh, i):
    """{point: uv} for each UV map, for polygon i."""
    out = {}
    for name, polys in mesh.uvs.items():
        c = polys[i]
        if c is not None:
            out[name] = dict(zip(mesh.polygons[i], c))
    return out


def joined(a, b):
    """The quad of triangles a and b round their shared edge, keeping a's
    winding; None when they share no edge."""
    shared = set(a) & set(b)
    if len(shared) != 2:
        return None
    other = [p for p in b if p not in shared][0]
    for k in range(3):
        s, e = a[k], a[(k + 1) % 3]
        if s in shared and e in shared:
            return a[:k + 1] + [other] + a[k + 1:]
    return None


def run(mesh, channels):
    if not channels["join"]:
        return None
    tris = [i for i in mesh.selection() if len(mesh.polygons[i]) == 3
            and mesh.kinds[i] in ("face", "subdiv", "catmull_clark")]
    pts = mesh.points

    def length(e):
        a, b = pts[e[0]], pts[e[1]]
        return sum((a[k] - b[k]) ** 2 for k in range(3))

    def longest(i):
        poly = mesh.polygons[i]
        edges = [tuple(sorted((poly[k], poly[(k + 1) % 3]))) for k in range(3)]
        return max(edges, key=length)

    across = {}
    for i in tris:
        across.setdefault(longest(i), []).append(i)
    gone = set()
    merged = {}
    for a in tris:
        if a in gone or a in merged:
            continue
        pair = [b for b in across[longest(a)] if b != a and b not in gone and b not in merged]
        if not pair:
            continue
        b = pair[0]
        quad = joined(mesh.polygons[a], mesh.polygons[b])
        if quad is None:
            continue
        merged[a] = (quad, b)
        gone.add(b)
    if not merged:
        print("No two triangles to join")
        return None
    out = mesh.copy()
    out.polygons, out.materials, out.parts, out.kinds = [], [], [], []
    out.uvs = {name: [] for name in mesh.uvs}
    for i, poly in enumerate(mesh.polygons):
        if i in gone:
            continue
        uv = corners_of(mesh, i)
        if i in merged:
            poly, b = merged[i]
            for name, m in corners_of(mesh, b).items():
                mine = uv.setdefault(name, {})
                for p, v in m.items():
                    mine.setdefault(p, v)
        out.polygons.append(list(poly))
        out.materials.append(mesh.materials[i])
        out.parts.append(mesh.parts[i])
        out.kinds.append(mesh.kinds[i])
        for name in mesh.uvs:
            m = uv.get(name)
            out.uvs[name].append([m.get(p) for p in poly] if m and all(p in m for p in poly) else None)
    # The removed edges have no crease any more.
    removed = set()
    for a, (quad, b) in merged.items():
        s = set(mesh.polygons[a]) & set(mesh.polygons[b])
        removed.add(tuple(sorted(s)))
    out.creases = {e: w for e, w in mesh.creases.items() if tuple(sorted(e)) not in removed}
    print("Joined %d pairs of triangles" % len(merged))
    return out
