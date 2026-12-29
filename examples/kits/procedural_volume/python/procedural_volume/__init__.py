# SPDX-License-Identifier: MIT
# Copyright (c) 2026 the Operandi contributors (see examples/kits/LICENSE).
"""Procedural Volume (example kit, docs/KITS.md "Volumes").

A noise cloud inside a sphere. Each change of the panel's values runs
update(): the cloud is computed (with numpy when it is installed, else
with plain Python, which is slow past 64^3), written with
operandi.write_vdb(..., serve=True) into the kit's cache folder and shown
by a VDB Volume item that points at the file. serve=True hands the voxels
to the viewport from memory, so it doesn't read the file back; Cycles and
export read the file.
"""
import math
import os
import time

import operandi

try:
    import numpy as np
except ImportError:  # the slow path below
    np = None

RESOLUTIONS = (64, 128, 256)
TAG = "PVOL"       # marks the VDB Volume this kit drives
_kit = None
_last = {}         # timings of the last update, for scripts measuring it


def start(kit):
    global _kit
    _kit = kit


def stop():
    pass


def _number(text, default):
    try:
        return float(text)
    except (TypeError, ValueError):
        return default


def _resolution(text):
    try:
        index = int(float(text))
    except (TypeError, ValueError):
        index = 1
    return RESOLUTIONS[max(0, min(len(RESOLUTIONS) - 1, index))]


# -- the cloud ----------------------------------------------------------------

LATTICE = 32       # the noise repeats every 32 units


def _lattice_values():
    """A fixed table of random values, the same every run."""
    state = 12345
    out = []
    for _ in range(LATTICE ** 3):
        state = (state * 1103515245 + 12345) & 0x7FFFFFFF
        out.append(state / 0x7FFFFFFF)
    return out


_TABLE = _lattice_values()


def _cloud_numpy(n, radius, scale, offset):
    lattice = np.asarray(_TABLE, dtype=np.float32).reshape((LATTICE,) * 3)
    side = 2.2 * radius
    voxel = side / n
    coords = (np.arange(n, dtype=np.float32) + 0.5) * voxel - side / 2
    x = coords[None, None, :]
    y = coords[None, :, None]
    z = coords[:, None, None]

    def value_noise(px, py, pz):
        ix, iy, iz = np.floor(px), np.floor(py), np.floor(pz)
        fx, fy, fz = px - ix, py - iy, pz - iz
        fx = fx * fx * (3 - 2 * fx)
        fy = fy * fy * (3 - 2 * fy)
        fz = fz * fz * (3 - 2 * fz)
        ix = ix.astype(np.int64) % LATTICE
        iy = iy.astype(np.int64) % LATTICE
        iz = iz.astype(np.int64) % LATTICE
        jx, jy, jz = (ix + 1) % LATTICE, (iy + 1) % LATTICE, (iz + 1) % LATTICE
        def lerp(a, b, t):
            return a + (b - a) * t
        x00 = lerp(lattice[iz, iy, ix], lattice[iz, iy, jx], fx)
        x10 = lerp(lattice[iz, jy, ix], lattice[iz, jy, jx], fx)
        x01 = lerp(lattice[jz, iy, ix], lattice[jz, iy, jx], fx)
        x11 = lerp(lattice[jz, jy, ix], lattice[jz, jy, jx], fx)
        return lerp(lerp(x00, x10, fy), lerp(x01, x11, fy), fz)

    noise = np.zeros((n, n, n), dtype=np.float32)
    amp, freq, total = 1.0, scale / radius, 0.0
    for _ in range(3):
        noise += amp * value_noise(x * freq, y * freq, (z + offset) * freq)
        total += amp
        amp *= 0.5
        freq *= 2.0
    noise /= total
    dist = np.sqrt(x * x + y * y + z * z) / radius
    shell = np.clip(1.0 - dist, 0.0, 1.0)
    density = np.clip((noise - 0.35) * 2.5, 0.0, 1.0) * np.sqrt(shell)
    return np.ascontiguousarray(density, dtype=np.float32), voxel


def _cloud_python(n, radius, scale, offset):
    import array
    side = 2.2 * radius
    voxel = side / n
    table = _TABLE
    L = LATTICE

    def at(ix, iy, iz):
        return table[((iz % L) * L + (iy % L)) * L + (ix % L)]

    def value_noise(px, py, pz):
        ix, iy, iz = math.floor(px), math.floor(py), math.floor(pz)
        fx, fy, fz = px - ix, py - iy, pz - iz
        fx = fx * fx * (3 - 2 * fx)
        fy = fy * fy * (3 - 2 * fy)
        fz = fz * fz * (3 - 2 * fz)
        a = at(ix, iy, iz) + (at(ix + 1, iy, iz) - at(ix, iy, iz)) * fx
        b = at(ix, iy + 1, iz) + (at(ix + 1, iy + 1, iz) - at(ix, iy + 1, iz)) * fx
        c = at(ix, iy, iz + 1) + (at(ix + 1, iy, iz + 1) - at(ix, iy, iz + 1)) * fx
        d = at(ix, iy + 1, iz + 1) + (at(ix + 1, iy + 1, iz + 1) - at(ix, iy + 1, iz + 1)) * fx
        ab = a + (b - a) * fy
        cd = c + (d - c) * fy
        return ab + (cd - ab) * fz

    out = array.array("f", bytes(4 * n * n * n))
    i = 0
    base = scale / radius
    for k in range(n):
        z = (k + 0.5) * voxel - side / 2
        for j in range(n):
            y = (j + 0.5) * voxel - side / 2
            for m in range(n):
                x = (m + 0.5) * voxel - side / 2
                dist = math.sqrt(x * x + y * y + z * z) / radius
                if dist < 1.0:
                    noise = (value_noise(x * base, y * base, (z + offset) * base)
                             + 0.5 * value_noise(x * base * 2, y * base * 2, (z + offset) * base * 2)
                             + 0.25 * value_noise(x * base * 4, y * base * 4, (z + offset) * base * 4)) / 1.75
                    v = min(1.0, max(0.0, (noise - 0.35) * 2.5)) * math.sqrt(1.0 - dist)
                    out[i] = v
                i += 1
    return out, voxel


def cloud(n, radius, scale, offset):
    """The cloud's density, n^3 float32 values (x fastest), and its voxel size."""
    if np is not None:
        return _cloud_numpy(n, radius, scale, offset)
    return _cloud_python(n, radius, scale, offset)


# -- the VDB Volume item ------------------------------------------------------

def _volume_item():
    found = operandi.items(tag=TAG)
    if found:
        return found[0]["id"], False
    item = operandi.create_item("volume.vdb", name="Procedural Cloud")
    operandi.set_tag(item, TAG, "cloud")
    return item, True


def update(resolution="1", radius="1", noise_scale="2", time_offset="0"):
    """Computes the cloud with the panel's values and shows it."""
    n = _resolution(resolution)
    radius = max(0.01, _number(radius, 1.0))
    scale = _number(noise_scale, 2.0)
    offset = _number(time_offset, 0.0)
    folders = _kit.folders if _kit else []
    if not folders:
        raise RuntimeError("The kit has no folder to write into")
    item, new = _volume_item()
    path = os.path.join(folders[0], str(item), "volume.vdb")

    t0 = time.perf_counter()
    density, voxel = cloud(n, radius, scale, offset)
    t1 = time.perf_counter()
    side = 2.2 * radius
    written = operandi.write_vdb(path, (n, n, n), (-side / 2,) * 3, voxel,
                                 {"density": density}, serve=True)
    t2 = time.perf_counter()
    if new:
        operandi.run("item.channel", item=item, name="vdbFile", value=path)
    _last.clear()
    _last.update(resolution=n, compute=t1 - t0, write_and_serve=t2 - t1,
                 bytes=written, path=path, numpy=np is not None)
    # The panel shows only what the same settings always give, so the
    # published-kits report stays stable; the timings vary per machine and
    # go to the kit's output (and _last) instead.
    status = "{0}^3: written and served ({1:.1f} MB)".format(n, written / 1e6)
    print("procedural_volume: {0}^3 computed in {1:.0f} ms{2}, written and served in {3:.0f} ms".format(
        n, (t1 - t0) * 1000, "" if np is not None else " (no numpy)", (t2 - t1) * 1000))
    try:
        operandi.panel_set("cloud", "status", status)
    except operandi.CommandError:
        pass  # no panel (headless); the line above already went to the output
