//! Edge Bevel on tightly packed points: where a polygon beside the strips
//! would cross itself, the points that passed each other close to one.
//!
//! `collapse_rounds` (edge_bevel_junctions.rs) closes a small round in the
//! middle of a polygon's bevelled side. Two places are left to this file,
//! both on a letter cut with Boolean (2026-12-30), whose corner has points
//! a few millimetres apart:
//! * the round reaches an edge that isn't bevelled (one that joins the hole
//!   to the outline), whose own new point slid past the round's;
//! * every side of the polygon is bevelled (the floor of the cut).
//!
//! A polygon that crosses itself has no surface: it was drawn as a fan of
//! triangles, black in renders. Only such a polygon is changed, and only if
//! closing its points gives it a surface.
use crate::Mesh;
use crate::edges::edge_bevel_junctions::{Def, close_run, move_def, newell};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// Points that become one, and where.
type Weld = (Vec<u32>, DVec3);

/// The bevel's new points on the polygons beside its strips.
#[derive(Clone, Copy)]
pub(super) struct NewPoints<'a> {
    pub mesh: &'a Mesh,
    /// At corners between two bevelled edges, by (polygon, point).
    pub inside: &'a BTreeMap<(usize, u32), u32>,
    /// On edges that aren't bevelled, by (bevelled point, far point).
    pub on_edge: &'a BTreeMap<(u32, u32), u32>,
}

impl NewPoints<'_> {
    /// Whether polygon `f`'s new outline crosses itself.
    pub(super) fn crosses(&self, f: usize, out: &Mesh) -> bool {
        let at = |id: u32| out.vertices[id as usize];
        crosses(&self.outline(f), newell(self.mesh, f), at)
    }
    /// Polygon `f`'s new outline, without the profile rows at strips' ends.
    fn outline(&self, f: usize) -> Vec<u32> {
        let r = &self.mesh.faces[f].vertices;
        let n = r.len();
        let mut out = Vec::with_capacity(n);
        for k in 0..n {
            let (before, v, after) = (r[(k + n - 1) % n], r[k], r[(k + 1) % n]);
            if let Some(&id) = self.inside.get(&(f, v)) {
                out.push(id);
                continue;
            }
            let slid = [before, after].map(|s| self.on_edge.get(&(v, s)).copied());
            match slid {
                [None, None] => out.push(v),
                [a, b] => out.extend(a.into_iter().chain(b)),
            }
        }
        out
    }
}

/// Closes the folds `closed` left, and returns it with their welds added.
pub(super) fn close_folds(
    new: NewPoints,
    is_sel: &impl Fn(u32, u32) -> bool,
    out: &mut Mesh,
    defs: &mut BTreeMap<u32, Def>,
    mut closed: Vec<Weld>,
) -> Vec<Weld> {
    let faces: BTreeSet<usize> = new.inside.keys().map(|&(f, _)| f).collect();
    for f in faces {
        let r = &new.mesh.faces[f].vertices;
        let whole = r.iter().all(|&v| new.inside.contains_key(&(f, v)));
        let welds = if whole {
            closed_ring(new, f, out)
        } else {
            passed_by_ends(new, f, is_sel, out)
        };
        if welds.is_empty() {
            continue;
        }
        let normal = newell(new.mesh, f);
        let outline = new.outline(f);
        if !crosses(&outline, normal, |id| out.vertices[id as usize]) {
            continue;
        }
        let all = joined(welds, &closed);
        let moved: BTreeMap<u32, DVec3> = (all.iter())
            .flat_map(|(ids, at)| ids.iter().map(move |&id| (id, *at)))
            .collect();
        let place = |id: u32| moved.get(&id).copied().unwrap_or(out.vertices[id as usize]);
        // A point can't close onto two places.
        let torn = all.iter().map(|(ids, _)| ids.len()).sum::<usize>() != moved.len();
        if torn || crosses(&outline, normal, place) {
            continue;
        }
        for (&id, &at) in &moved {
            out.vertices[id as usize] = at;
            move_def(defs, id, at, new.mesh);
        }
        closed = all;
    }
    closed
}

/// `welds` with the groups of `closed`: groups sharing a point become one, at
/// the place `welds` gives it.
fn joined(welds: Vec<Weld>, closed: &[Weld]) -> Vec<Weld> {
    let mut all = welds;
    for (ids, at) in closed {
        match all
            .iter_mut()
            .find(|(have, _)| ids.iter().any(|id| have.contains(id)))
        {
            Some((have, _)) => {
                have.extend(ids);
                have.sort_unstable();
                have.dedup();
            }
            None => all.push((ids.clone(), *at)),
        }
    }
    all
}

/// Where a run of bevelled edges ends on an edge that isn't, the corner
/// points its end point has passed close onto that end point: it stays on its
/// edge, so the polygon across that edge doesn't change.
fn passed_by_ends(
    new: NewPoints,
    f: usize,
    is_sel: &impl Fn(u32, u32) -> bool,
    out: &Mesh,
) -> Vec<Weld> {
    let r = &new.mesh.faces[f].vertices;
    let n = r.len();
    let normal = newell(new.mesh, f);
    let old = |k: usize| new.mesh.vertices[r[k % n] as usize];
    let mut welds: Vec<Weld> = Vec::new();
    for k in 0..n {
        // Both ways round from corner `k`: along the run, and off it.
        for (step, off) in [(1, n - 1), (n - 1, 1)] {
            let (along, away) = (r[(k + step) % n], r[(k + off) % n]);
            let Some(&end) = new.on_edge.get(&(r[k], away)) else {
                continue;
            };
            if !is_sel(r[k], along) {
                continue;
            }
            let at = out.vertices[end as usize];
            // The edge the end point lies on, before and after the bevel (a
            // nearly parallel one turns to make room).
            let far = new.on_edge.get(&(away, r[k])).copied().unwrap_or(away);
            let before = new.mesh.vertices[away as usize] - old(k);
            let after = out.vertices[far as usize] - at;
            let side = |edge: DVec3, p: DVec3| edge.cross(p).dot(normal);
            // Behind the end point, or across that edge.
            let passes =
                |p: DVec3, run: DVec3| p.dot(run) < 0. || side(after, p) * side(before, run) < 0.;
            let passed: Vec<u32> = (1..n)
                .map(|j| k + j * step)
                .map_while(|j| {
                    let &id = new.inside.get(&(f, r[j % n]))?;
                    passes(out.vertices[id as usize] - at, old(j) - old(k)).then_some(id)
                })
                .collect();
            // A point both ends have passed closes onto the first.
            let free = |id: &u32| !welds.iter().any(|(ids, _)| ids.contains(id));
            let ids: Vec<u32> = passed.into_iter().take_while(free).collect();
            if !ids.is_empty() {
                welds.push((std::iter::once(end).chain(ids).collect(), at));
            }
        }
    }
    welds
}

/// A polygon with every side bevelled: [`close_run`] all the way round,
/// starting at its longest side.
fn closed_ring(new: NewPoints, f: usize, out: &Mesh) -> Vec<Weld> {
    let r = &new.mesh.faces[f].vertices;
    let n = r.len();
    let old = |k: usize| new.mesh.vertices[r[k % n] as usize];
    // Side k runs from corner k to corner k + 1.
    let side = |k: usize| old(k + 1) - old(k);
    let longest = |a: &usize, b: &usize| {
        let length = |k: usize| side(k).length_squared();
        length(*a).total_cmp(&length(*b))
    };
    let Some(first) = (0..n).max_by(longest) else {
        return Vec::new();
    };
    // Node j lies between sides `first + j` and `first + j + 1`.
    let ids: Vec<u32> = (0..n)
        .map(|j| new.inside[&(f, r[(first + j + 1) % n])])
        .collect();
    let raw: Vec<DVec3> = ids.iter().map(|&id| out.vertices[id as usize]).collect();
    let lines: Vec<(DVec3, DVec3)> = (0..=n)
        .map(|j| {
            let through = raw[(j + n - 1) % n];
            (through, side(first + j).normalize_or_zero())
        })
        .collect();
    let Some((active, at)) = close_run(&lines, &raw, newell(new.mesh, f)) else {
        return Vec::new();
    };
    (active.windows(2).zip(at))
        .filter(|(w, _)| w[1] - w[0] > 1)
        .map(|(w, at)| (ids[w[0]..w[1]].to_vec(), at))
        .collect()
}

/// Whether the outline crosses itself, seen along `normal`. Points at one
/// place count as one.
fn crosses(outline: &[u32], normal: DVec3, at: impl Fn(u32) -> DVec3) -> bool {
    let (u, v) = normal.any_orthonormal_pair();
    let mut q: Vec<DVec2> = (outline.iter())
        .map(|&id| at(id))
        .map(|p| DVec2::new(p.dot(u), p.dot(v)))
        .collect();
    q.dedup();
    if q.first() == q.last() {
        q.pop();
    }
    let n = q.len();
    let turn = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    let apart = |a: usize, b: usize| {
        let (a0, a1, b0, b1) = (q[a], q[(a + 1) % n], q[b], q[(b + 1) % n]);
        a0.max(a1).cmplt(b0.min(b1)).any() || b0.max(b1).cmplt(a0.min(a1)).any()
    };
    let cross = |a: usize, b: usize| {
        let (a0, a1, b0, b1) = (q[a], q[(a + 1) % n], q[b], q[(b + 1) % n]);
        turn(a0, a1, b0) * turn(a0, a1, b1) < 0. && turn(b0, b1, a0) * turn(b0, b1, a1) < 0.
    };
    (0..n).any(|a| {
        let last = if a == 0 { n.saturating_sub(1) } else { n };
        (a + 2..last).any(|b| !apart(a, b) && cross(a, b))
    })
}
