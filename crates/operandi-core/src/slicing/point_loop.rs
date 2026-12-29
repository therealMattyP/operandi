//! Loop Slice round one point (spec loop-slice-cone-2026-12-22, LSC-09..13,
//! measured on cones, triangle fans and strips).
//!
//! A picked edge's ring is first walked straight across quads both ways.
//! If that walk closes, crosses two or more polygons, or never meets a
//! triangle or n-gon, it is the cut (the triangle or n-gon at an end only
//! takes the new point, LSC-10). If it crosses one polygon or none before a
//! triangle or n-gon, the cut is instead a small loop round one end of the
//! picked edge: every polygon round that point has its corner cut off
//! (LSC-11). A cone's side edge loops round the tip; a rim edge of a
//! one-segment cone loops round one rim point.
use super::slice::{Ring, walk_ring};
use crate::slice_cut::faces_of_edge;
use crate::topology_cache::PointFaces;
use crate::{Mesh, Result};
use std::collections::{BTreeMap, BTreeSet};

/// The most polygons the walk may cross before a triangle or n-gon and
/// still give a loop round a point (LSC-11: 0 and 1 loop, 2 cut a ring).
const POINT_LOOP_MAX_CROSSED: usize = 1;

/// The cut for the ring picked at `a`–`b`: the walked ring, or a loop round
/// one end of the edge (LSC-09..11).
pub(super) fn ring_or_point_loop(mesh: &Mesh, a: u32, b: u32, ngon: bool) -> Result<Ring> {
    let point_faces = mesh.point_faces();
    if faces_of_edge(mesh, &point_faces, a, b).len() > 2 {
        // Not manifold: the walk says so.
        return walk_ring(mesh, a, b, None, ngon);
    }
    let ring = walk_ring(mesh, a, b, None, ngon).ok();
    if loops_round_a_point(mesh, &point_faces, (a, b), ring.as_ref()) {
        return loop_round(mesh, busier_end(mesh, &point_faces, a, b));
    }
    ring.ok_or_else(|| super::slice::NO_QUAD.into())
}

/// The walked ring (`None`: nothing crossed) is short and stops at a
/// triangle or n-gon, so the cut loops round a point (LSC-11).
fn loops_round_a_point(
    mesh: &Mesh,
    point_faces: &PointFaces,
    start: (u32, u32),
    ring: Option<&Ring>,
) -> bool {
    let short = ring.is_none_or(|r| !r.closed && r.splits.len() <= POINT_LOOP_MAX_CROSSED);
    short && ends_at_a_stop(mesh, point_faces, start, ring)
}

/// The ring to store for a click on edge `a`–`b`: lower point first, except
/// where the cut loops round a point and both ends have as many edges.
/// There the end nearer the click goes first, so the loop goes round it
/// (Jason's call 2026-12-22, LSC-D1; the reference's pick depends on the
/// view, LSC-26).
pub fn picked_ring(mesh: &Mesh, a: u32, b: u32, near_a: bool, ngon: bool) -> (u32, u32) {
    let key = (a.min(b), a.max(b));
    let point_faces = mesh.point_faces();
    if faces_of_edge(mesh, &point_faces, a, b).len() > 2 {
        return key;
    }
    let ring = walk_ring(mesh, a, b, None, ngon).ok();
    let tied = edges_at(mesh, &point_faces, a) == edges_at(mesh, &point_faces, b);
    if tied && loops_round_a_point(mesh, &point_faces, (a, b), ring.as_ref()) {
        if near_a { (a, b) } else { (b, a) }
    } else {
        key
    }
}

/// The walk (or, with nothing crossed, the picked edge) ends beside a
/// polygon it couldn't cross: a triangle or n-gon, not a border.
fn ends_at_a_stop(
    mesh: &Mesh,
    point_faces: &PointFaces,
    start: (u32, u32),
    ring: Option<&Ring>,
) -> bool {
    let (ends, crossed): (Vec<(u32, u32)>, BTreeSet<usize>) = match ring {
        Some(r) => {
            let mut used = vec![0usize; r.edges.len()];
            for &(_, [i, j]) in &r.splits {
                used[i] += 1;
                used[j] += 1;
            }
            let ends = (0..r.edges.len())
                .filter(|&e| used[e] == 1)
                .map(|e| r.edges[e])
                .collect();
            (ends, r.splits.iter().map(|&(f, _)| f).collect())
        }
        None => (vec![start], BTreeSet::new()),
    };
    ends.iter().any(|&(p, q)| {
        faces_of_edge(mesh, point_faces, p, q)
            .iter()
            .any(|f| !crossed.contains(f))
    })
}

/// The end of `a`–`b` with more edges meeting at it; `a` on a tie (LSC-12;
/// a click stores the end nearer it first, see [`picked_ring`]).
fn busier_end(mesh: &Mesh, point_faces: &PointFaces, a: u32, b: u32) -> u32 {
    if edges_at(mesh, point_faces, b) > edges_at(mesh, point_faces, a) {
        b
    } else {
        a
    }
}

/// How many polygon edges meet at point `v`.
fn edges_at(mesh: &Mesh, point_faces: &PointFaces, v: u32) -> usize {
    let mut others = BTreeSet::new();
    for (_, before, after) in corners_at(mesh, point_faces, v) {
        others.insert(before);
        others.insert(after);
    }
    others.len()
}

/// Each polygon with a corner at `v`, with the points before and after `v`
/// in it (curves and degenerate corners left out).
fn corners_at(mesh: &Mesh, point_faces: &PointFaces, v: u32) -> Vec<(usize, u32, u32)> {
    let mut faces: Vec<usize> = point_faces.of(v).iter().map(|&f| f as usize).collect();
    faces.dedup();
    faces
        .into_iter()
        .filter(|&f| !mesh.is_polyline(f))
        .filter_map(|f| {
            let vs = &mesh.faces[f].vertices;
            let n = vs.len();
            let i = vs.iter().position(|&x| x == v)?;
            let (before, after) = (vs[(i + n - 1) % n], vs[(i + 1) % n]);
            (n >= 3 && before != after && before != v && after != v).then_some((f, before, after))
        })
        .collect()
}

/// The loop round point `v` (see [`point_loop`]).
pub(super) fn loop_round(mesh: &Mesh, v: u32) -> Result<Ring> {
    point_loop(mesh, &mesh.point_faces(), v)
}

/// The loop round point `v`: each polygon there cut between its two edges
/// at `v`, those edges running out from `v` (so Position counts from the
/// point, provisional for positions other than 50%). Closed round an inside
/// point, open from border to border at a border point (LSC-11).
fn point_loop(mesh: &Mesh, point_faces: &PointFaces, v: u32) -> Result<Ring> {
    let corners = corners_at(mesh, point_faces, v);
    if corners.is_empty() {
        return Err("Loop Slice needs a polygon next to the ring's edge".into());
    }
    // The corners on each edge out of `v`.
    let mut on_spoke: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (k, &(_, before, after)) in corners.iter().enumerate() {
        on_spoke.entry(before).or_default().push(k);
        on_spoke.entry(after).or_default().push(k);
    }
    if on_spoke.values().any(|c| c.len() > 2) {
        return Err(
            "Loop Slice can't loop round a point where three polygons share an edge".into(),
        );
    }
    // Start at a border edge if there is one, so an open fan is walked end
    // to end.
    let start = on_spoke
        .iter()
        .find(|(_, c)| c.len() == 1)
        .map_or(corners[0].1, |(&w, _)| w);
    let mut edges = vec![(v, start)];
    let mut index: BTreeMap<u32, usize> = BTreeMap::from([(start, 0)]);
    let mut splits = Vec::with_capacity(corners.len());
    let mut done: BTreeSet<usize> = BTreeSet::new();
    let mut closed = false;
    let mut at = start;
    while let Some(&k) = on_spoke[&at].iter().find(|k| !done.contains(k)) {
        done.insert(k);
        let (face, before, after) = corners[k];
        let next = if before == at { after } else { before };
        let from = index[&at];
        let to = match index.get(&next) {
            Some(&i) => {
                closed = true;
                i
            }
            None => {
                edges.push((v, next));
                index.insert(next, edges.len() - 1);
                edges.len() - 1
            }
        };
        splits.push((face, [from, to]));
        if closed {
            break;
        }
        at = next;
    }
    if done.len() != corners.len() {
        return Err("Loop Slice can't loop round a point that joins separate surfaces".into());
    }
    Ok(Ring {
        edges,
        splits,
        closed,
    })
}
