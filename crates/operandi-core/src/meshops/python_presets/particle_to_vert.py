# python
# Particle to Vert: a point on every particle of the point sources under
# Inputs (a Particles item, or a mesh that is only points), carrying the
# particle's rotation and scale as the Replica Rotation and Replica
# Scale maps, so a Replicator on this item copies onto the particles,
# turned and sized like them. Keep Base Mesh keeps the mesh below.
# Rewritten from pyMop's Particle to Vert preset (MIT, see Operandi's NOTICE).
# channels:
#   keep_base: boolean = True  "Keep Base Mesh"


def run(mesh, channels):
    out = mesh.copy() if channels["keep_base"] else Mesh()
    count = 0
    for system in particles:
        for p in system:
            v = out.add_point(p["pos"])
            out.rotations[v] = p["rotation"]
            out.scales[v] = p["scale"]
            count += 1
    if not count:
        print("Link a Particles item, or a mesh of points, under Inputs")
    return out
