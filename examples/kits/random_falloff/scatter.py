# SPDX-FileCopyrightText: 2025-2026 Yoshiaki Tazaki
# SPDX-FileCopyrightText: 2026 Operandi contributors
#
# SPDX-License-Identifier: MPL-2.0
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this file,
# You can obtain one at https://mozilla.org/MPL/2.0/.
#
# After Yoshiaki Tazaki's RandomFalloff kit
# (https://github.com/tazee/RandomFalloff, 25cc815): its sources, seed and
# bipolar range, as a kit for Operandi. It draws the same numbers as
# Operandi's own Random falloff, which also comes from that kit.
"""Random Falloff: one random weight for each selected element, connected
piece or part."""

ELEMENT, ISLAND, PART = range(3)
BITS = (1 << 64) - 1


def draw(seed, salt, bipolar):
    """The random number of `salt`: always the same one for a seed."""
    z = (((seed << 32) ^ salt) + 0x9E3779B97F4A7C15) & BITS
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & BITS
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & BITS
    z ^= z >> 31
    number = (z >> 11) / (1 << 53)
    return number * 2.0 - 1.0 if bipolar else number


def salt_of(text):
    """A number for a name, the same on every computer."""
    h = 0xCBF29CE484222325
    for byte in text.encode():
        h = ((h ^ byte) * 0x100000001B3) & BITS
    return h


def edges_of(mesh):
    """Every edge once, as (lower point, higher point)."""
    edges = set()
    for corners in mesh.polygons:
        for n, a in enumerate(corners):
            b = corners[n - 1]
            if a != b:
                edges.add((min(a, b), max(a, b)))
    return edges


def elements(mesh, mode):
    """The selected elements, or all: a salt for each, and its points."""
    if mode == "polygon":
        return [(n, mesh.polygons[n]) for n in polygons(mesh)]
    if mode == "edge":
        edges = edges_of(mesh)
        if mesh.selected is not None:
            edges = {(min(a, b), max(a, b)) for a, b in mesh.selected}
        return [(a << 32 | b, (a, b)) for a, b in sorted(edges)]
    points = mesh.selected if mode == "point" and mesh.selected is not None else None
    return [(p, (p,)) for p in (range(len(mesh.points)) if points is None else points)]


def polygons(mesh):
    """The selected polygons, or all of them."""
    if mesh.selected is None or mesh.selected_element != "polygon":
        return range(len(mesh.polygons))
    return sorted(mesh.selected)


def islands(mesh):
    """The connected pieces of the polygons: a salt for each polygon's piece,
    and the polygon's points."""
    joined = {}

    def first(polygon):
        while joined[polygon] != polygon:
            joined[polygon] = joined[joined[polygon]]
            polygon = joined[polygon]
        return polygon

    owner = {}
    chosen = polygons(mesh)
    for n in chosen:
        joined[n] = n
        for point in mesh.polygons[n]:
            # A point the piece shares with an earlier one joins the two.
            joined[first(n)] = first(owner.setdefault(point, n))
    return [(first(n), mesh.polygons[n]) for n in chosen]


def scatter(mesh, values, context):
    if values["source"] == ELEMENT:
        groups = elements(mesh, context.mode)
    elif values["source"] == ISLAND:
        groups = islands(mesh)
    else:
        groups = [(salt_of(mesh.parts[n] or ""), mesh.polygons[n]) for n in polygons(mesh)]
    # What isn't in any group stays where it is.
    weights = [0.0] * len(mesh.points)
    taken = set()
    for salt, points in groups:
        weight = draw(values["seed"], salt, values["bipolar"])
        for point in points:
            # A point of several elements has the weight of the first.
            if point not in taken:
                taken.add(point)
                weights[point] = weight
    return weights
