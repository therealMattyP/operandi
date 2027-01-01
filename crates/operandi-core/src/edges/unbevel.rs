//! Unbevel (edge.unbevel): takes a bevel back into the sharp edge it came
//! from (UNB-xx, unbevel-2026-12-31).
//!
//! The faces a bevel made are found from the selected edges, in one of two
//! ways, and closed up: every set of points that came from one old point
//! goes back to where the flat faces around it meet (UNB-11).
//!
//! - **Along** (ours): the long edges, all rows or just the two outer ones.
//!   Corner patches between beveled edges close too, so a fully beveled
//!   shape comes back in one go (ours: the reference can't).
//! - **Across** (UNB-10): the short edges across the bevel, at both ends.
//!
//! Anything else is refused and changes nothing (UNB-30, UNB-31, ours): the
//! reference wrecks the shape in some of those cases.
use crate::edge_commands::{finish, unit, weld};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

type Edge = (u32, u32);
type Edges = BTreeSet<Edge>;

const HOW: &str = "Unbevel found no bevel it can take back here. Select the long edges \
                   along the bevel, or the short edges across it at both ends. Nothing changed";
/// How far a flat face may miss the common point, as a share of the bevel's
/// size there.
const FLAT_TOLERANCE: f64 = 1e-3;
/// Two faces closer in direction than this (the sine) don't make an edge.
const SAME_PLANE: f64 = 1e-3;
/// A restored point further off than this many bevel sizes isn't one.
const REACH: f64 = 50.;
/// A row this many times wider than its neighbour is the flat face between
/// two bevels, not a row of one.
const FLAT_ROW: f64 = 2.;

pub(crate) fn unbevel(mesh: &Mesh, edges: &[Edge]) -> Result<(Mesh, Vec<Edge>)> {
    let chosen: Edges = edges.iter().map(|&(a, b)| edge_key(a, b)).collect();
    let topology = Topology::of(mesh);
    let rows = crossed_quads(mesh, &chosen);
    if let Some((out, points)) = along(mesh, &topology, &chosen, &rows) {
        let ends = chosen.iter().filter_map(|&(a, b)| {
            let (x, y) = (points[a as usize]?, points[b as usize]?);
            (x != y).then(|| edge_key(x, y))
        });
        let mut sharp: Vec<Edge> = ends.collect();
        sharp.sort_unstable();
        sharp.dedup();
        return Ok((out, sharp));
    }
    // UNB-17: nothing is selected afterwards.
    if let Some((out, _)) = across(mesh, &topology, &chosen, &rows) {
        return Ok((out, Vec::new()));
    }
    close_by_sides(mesh, &chosen)
}

/// Which polygons use each edge. Curves have none.
struct Topology(BTreeMap<Edge, Vec<usize>>);
impl Topology {
    fn of(mesh: &Mesh) -> Self {
        let mut faces: BTreeMap<Edge, Vec<usize>> = BTreeMap::new();
        for f in (0..mesh.faces.len()).filter(|&f| !mesh.is_polyline(f)) {
            for e in sides_of(mesh, f) {
                faces.entry(e).or_default().push(f);
            }
        }
        Self(faces)
    }
    fn faces(&self, e: Edge) -> &[usize] {
        self.0.get(&e).map_or(&[], Vec::as_slice)
    }
}

fn sides_of(mesh: &Mesh, f: usize) -> impl Iterator<Item = Edge> + '_ {
    let v = &mesh.faces[f].vertices;
    (0..v.len()).map(|i| edge_key(v[i], v[(i + 1) % v.len()]))
}

/// The side of quad `f` opposite `e`, when `f` is a quad with neither of the
/// other two sides in `stop`.
fn opposite(mesh: &Mesh, f: usize, e: Edge, stop: &Edges) -> Option<Edge> {
    let s: Vec<Edge> = sides_of(mesh, f).collect();
    let i = s.iter().position(|&x| x == e)?;
    (s.len() == 4 && !stop.contains(&s[(i + 1) % 4]) && !stop.contains(&s[(i + 3) % 4]))
        .then(|| s[(i + 2) % 4])
}

/// The quads with two opposite sides chosen and the other two not.
fn crossed_quads(mesh: &Mesh, chosen: &Edges) -> BTreeSet<usize> {
    let crossed = |f: &usize| {
        !mesh.is_polyline(*f)
            && sides_of(mesh, *f).any(|e| {
                chosen.contains(&e)
                    && opposite(mesh, *f, e, chosen).is_some_and(|o| chosen.contains(&o))
            })
    };
    (0..mesh.faces.len()).filter(crossed).collect()
}

fn middle(mesh: &Mesh, (a, b): Edge) -> DVec3 {
    (mesh.vertices[a as usize] + mesh.vertices[b as usize]) * 0.5
}

/// The long edges are chosen: the rows between them close up.
fn along(
    mesh: &Mesh,
    topology: &Topology,
    chosen: &Edges,
    rows: &BTreeSet<usize>,
) -> Option<(Mesh, Vec<Option<u32>>)> {
    let (rows, long) = if rows.is_empty() {
        rows_between(mesh, topology, chosen)
    } else {
        (rows.clone(), chosen.clone())
    };
    let narrow = without_flat_rows(mesh, topology, &rows, &long);
    let mut tries = vec![&rows];
    if narrow != rows {
        tries.push(&narrow);
    }
    tries.into_iter().find_map(|rows| {
        let short = rows
            .iter()
            .flat_map(|&f| sides_of(mesh, f))
            .filter(|e| !long.contains(e))
            .collect();
        close(mesh, topology, rows, &short)
    })
}

/// Only the two outer long edges are chosen: the rows of quads from one to
/// the other, the narrower way round, and every long edge on the way.
fn rows_between(mesh: &Mesh, topology: &Topology, chosen: &Edges) -> (BTreeSet<usize>, Edges) {
    let walk = |from: Edge, first: usize| {
        let (mut at, mut face) = (from, first);
        let (mut width, mut faces, mut long) = (0., vec![], vec![from]);
        while faces.len() < mesh.faces.len() {
            let next = opposite(mesh, face, at, chosen)?;
            width += middle(mesh, at).distance(middle(mesh, next));
            faces.push(face);
            long.push(next);
            if chosen.contains(&next) {
                return (next != from).then_some((width, next, faces, long));
            }
            let [a, b] = *topology.faces(next) else {
                return None;
            };
            (at, face) = (next, if a == face { b } else { a });
        }
        None
    };
    let narrowest: BTreeMap<Edge, _> = chosen
        .iter()
        .filter_map(|&e| {
            let ways = topology.faces(e).iter().filter_map(|&f| walk(e, f));
            Some((e, ways.min_by(|a, b| a.0.total_cmp(&b.0))?))
        })
        .collect();
    let (mut rows, mut long) = (BTreeSet::new(), chosen.clone());
    for (e, (width, end, faces, edges)) in &narrowest {
        // The way there is the narrowest from the other end as well.
        let back = narrowest.get(end);
        if back.is_some_and(|b| b.1 == *e && (b.0 - width).abs() <= width * 1e-9) {
            rows.extend(faces);
            long.extend(edges);
        }
    }
    (rows, long)
}

/// `rows` less the flat faces between two bevels, which look like rows when
/// the bevels run the same way (a column's four upright edges).
fn without_flat_rows(
    mesh: &Mesh,
    topology: &Topology,
    rows: &BTreeSet<usize>,
    long: &Edges,
) -> BTreeSet<usize> {
    let width = |f: usize| {
        let mut s = sides_of(mesh, f).filter(|e| long.contains(e));
        let (a, b) = (s.next()?, s.next()?);
        Some(middle(mesh, a).distance(middle(mesh, b)))
    };
    let flat = |&f: &usize| {
        let Some(own) = width(f) else {
            return false;
        };
        sides_of(mesh, f).filter(|e| long.contains(e)).any(|e| {
            let near = topology.faces(e).iter();
            near.filter(|&&g| g != f && rows.contains(&g))
                .any(|&g| width(g).is_some_and(|w| own > w * FLAT_ROW))
        })
    };
    rows.iter().copied().filter(|f| !flat(f)).collect()
}

/// The short edges at both ends are chosen (UNB-10): every chosen edge has a
/// row whose other end is chosen too.
fn across(
    mesh: &Mesh,
    topology: &Topology,
    chosen: &Edges,
    rows: &BTreeSet<usize>,
) -> Option<(Mesh, Vec<Option<u32>>)> {
    let ends_a_row = |&e: &Edge| topology.faces(e).iter().any(|f| rows.contains(f));
    if rows.is_empty() || !chosen.iter().all(ends_a_row) {
        return None;
    }
    close(mesh, topology, rows, chosen)
}

/// Closes `rows` and the corner patches between them: the points joined by
/// `short` edges, or by a patch, become one. `None` when that wouldn't give
/// back a sharp shape.
fn close(
    mesh: &Mesh,
    topology: &Topology,
    rows: &BTreeSet<usize>,
    short: &Edges,
) -> Option<(Mesh, Vec<Option<u32>>)> {
    let mut gone = rows.clone();
    let mut joins = short.clone();
    for patch in patches(mesh, topology, rows, short) {
        joins.extend(sides_of(mesh, patch));
        gone.insert(patch);
    }
    let mut around: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for f in (0..mesh.faces.len()).filter(|f| !gone.contains(f)) {
        for &v in &mesh.faces[f].vertices {
            around.entry(v).or_default().push(f);
        }
    }
    let mut groups = Vec::new();
    for points in joined(&joins) {
        let faces: BTreeSet<usize> = points
            .iter()
            .filter_map(|v| around.get(v))
            .flatten()
            .copied()
            .collect();
        let at = meeting_point(mesh, &points, &faces)?;
        groups.push((points, at));
    }
    if groups.is_empty() {
        return None;
    }
    let (out, points) = weld(mesh, &groups, "Unbevel").ok()?;
    // Exactly the bevel's own polygons went.
    (out.faces.len() + gone.len() == mesh.faces.len())
        .then_some(())
        .and_then(|()| finish(out, "Unbevel").ok())
        .map(|out| (out, points))
}

/// The polygons of corner patches: areas with nothing but `short` edges
/// around them.
fn patches(
    mesh: &Mesh,
    topology: &Topology,
    rows: &BTreeSet<usize>,
    short: &Edges,
) -> BTreeSet<usize> {
    let row_side: Edges = rows.iter().flat_map(|&f| sides_of(mesh, f)).collect();
    let mut seen = rows.clone();
    let mut out = BTreeSet::new();
    for &e in short {
        for &start in topology.faces(e) {
            if !seen.insert(start) {
                continue;
            }
            let (mut area, mut enclosed, mut next) = (vec![], true, vec![start]);
            while let Some(f) = next.pop() {
                area.push(f);
                for e in sides_of(mesh, f).filter(|e| !short.contains(e)) {
                    let faces = topology.faces(e);
                    // A long edge of a row, or the mesh's rim.
                    enclosed &= !row_side.contains(&e) && faces.len() == 2;
                    next.extend(faces.iter().copied().filter(|&g| seen.insert(g)));
                }
            }
            if enclosed {
                out.extend(area);
            }
        }
    }
    out
}

/// The sets of points `joins` connects.
fn joined(joins: &Edges) -> Vec<Vec<u32>> {
    let mut near: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(a, b) in joins {
        near.entry(a).or_default().push(b);
        near.entry(b).or_default().push(a);
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for &start in near.keys() {
        if !seen.insert(start) {
            continue;
        }
        let (mut set, mut next) = (vec![], vec![start]);
        while let Some(v) = next.pop() {
            set.push(v);
            next.extend(near[&v].iter().copied().filter(|&w| seen.insert(w)));
        }
        set.sort_unstable();
        out.push(set);
    }
    out
}

/// Where the planes of `faces` meet, nearest the middle of `points`: a point
/// for three or more directions, on the edge for two. `None` when they don't
/// meet in one place, or all face one way.
fn meeting_point(mesh: &Mesh, points: &[u32], faces: &BTreeSet<usize>) -> Option<DVec3> {
    let p = |v: u32| mesh.vertices[v as usize];
    let centre = points.iter().map(|&v| p(v)).sum::<DVec3>() / points.len() as f64;
    let size = points
        .iter()
        .map(|&v| p(v).distance(centre))
        .fold(0., f64::max);
    let mut at = centre;
    let mut free: Vec<DVec3> = Vec::new();
    for &f in faces {
        let normal = mesh.normal(f);
        let on = mesh.faces[f].vertices.iter().find(|v| points.contains(v))?;
        let off = normal.dot(p(*on) - at);
        // The part of this plane's direction the earlier ones leave free, so
        // moving along it keeps the point on their planes.
        let mut along = normal;
        for d in &free {
            along -= *d * d.dot(along);
        }
        let share = along.length();
        if share > SAME_PLANE {
            let step = along / share;
            at += step * (off / share);
            free.push(step);
        } else if off.abs() > size * FLAT_TOLERANCE {
            return None;
        }
    }
    (free.len() >= 2 && at.is_finite() && at.distance(centre) <= size * REACH).then_some(at)
}

/// One row between two long rows of edges, whose neighbours aren't flat: each
/// pair of points goes where the edges leaving it come closest.
fn close_by_sides(mesh: &Mesh, chosen: &Edges) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let strips = crossed_quads(mesh, chosen);
    let mut cross = Edges::new();
    for &f in &strips {
        cross.extend(sides_of(mesh, f).filter(|e| !chosen.contains(e)));
    }
    if strips.is_empty() {
        return Err(HOW.into());
    }
    // A bevel point joins one other point, across its own strip. Where it
    // has more, pairing the points up can't bring the edge back.
    let mut joined = BTreeSet::new();
    if !cross
        .iter()
        .all(|&(a, b)| joined.insert(a) && joined.insert(b))
    {
        return Err(HOW.into());
    }
    let in_strip = |x: u32, y: u32| {
        strips.iter().any(|&f| {
            let vs = &mesh.faces[f].vertices;
            (0..4).any(|i| edge_key(vs[i], vs[(i + 1) % 4]) == edge_key(x, y))
        })
    };
    let p = |v: u32| mesh.vertices[v as usize];
    // The side edge leaving a strip point (not on any strip polygon).
    let side = |u: u32| -> Result<DVec3> {
        let mut found: Option<u32> = None;
        for e in mesh.edges() {
            let w = if e.0 == u {
                e.1
            } else if e.1 == u {
                e.0
            } else {
                continue;
            };
            if !in_strip(u, w) && !chosen.contains(&e) {
                if found.is_some_and(|x| x != w) {
                    return Err("Unbevel needs one side edge at each bevel point".to_string());
                }
                found = Some(w);
            }
        }
        if let Some(w) = found {
            return unit(p(u) - p(w), "Unbevel side");
        }
        // Inside corner of one neighbouring polygon (e.g. a bevelled cap):
        // continue outward along the corner bisector in its plane.
        let rails: Vec<u32> = chosen
            .iter()
            .filter_map(|&(x, y)| (x == u).then_some(y).or((y == u).then_some(x)))
            .collect();
        let [r0, r1] = rails[..] else {
            return Err("Unbevel needs one side edge at each bevel point".into());
        };
        let owner = (0..mesh.faces.len())
            .find(|&f| {
                let vs = &mesh.faces[f].vertices;
                !strips.contains(&f)
                    && (0..vs.len())
                        .any(|i| edge_key(vs[i], vs[(i + 1) % vs.len()]) == edge_key(u, r0))
                    && (0..vs.len())
                        .any(|i| edge_key(vs[i], vs[(i + 1) % vs.len()]) == edge_key(u, r1))
            })
            .ok_or("Unbevel needs one side edge at each bevel point")?;
        let vs = &mesh.faces[owner].vertices;
        let normal = mesh.normal(owner);
        let i = vs.iter().position(|&x| x == u).unwrap_or(0);
        let (prev, next) = (vs[(i + vs.len() - 1) % vs.len()], vs[(i + 1) % vs.len()]);
        let n1 = unit(normal.cross(p(next) - p(u)), "Unbevel corner")?;
        let n2 = unit(normal.cross(p(u) - p(prev)), "Unbevel corner")?;
        unit(-(n1 + n2), "Unbevel corner")
    };
    let mut groups = Vec::new();
    for &(u, v) in &cross {
        let (du, dv) = (side(u)?, side(v)?);
        let r = p(u) - p(v);
        let b = du.dot(dv);
        let den = 1. - b * b;
        if den < 1e-9 {
            return Err("Unbevel sides are parallel; there is no edge to restore".into());
        }
        let t = (b * dv.dot(r) - du.dot(r)) / den;
        let s = (dv.dot(r) - b * du.dot(r)) / den;
        groups.push((vec![u, v], (p(u) + du * t + p(v) + dv * s) * 0.5));
    }
    let (out, remap) = weld(mesh, &groups, "Unbevel")?;
    let mut sharp: BTreeSet<(u32, u32)> = BTreeSet::new();
    for &(a, b) in chosen {
        if let (Some(x), Some(y)) = (remap[a as usize], remap[b as usize])
            && x != y
        {
            sharp.insert(edge_key(x, y));
        }
    }
    Ok((finish(out, "Unbevel")?, sharp.into_iter().collect()))
}
