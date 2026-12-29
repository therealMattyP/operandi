//! Edge Relax on a plain edge selection (spec add-loop-options v1.1,
//! AL2-04; tool-recheck-2026-12-22, ESR-02).
//!
//! When the selected edges aren't a bevel strip, each selected open chain
//! p0..pn-1 (three or more edges) is relaxed into a smooth curve:
//! - p0 and pn-1 never move; Offset slides p1 and pn-2 outward along the
//!   end edges (p0→p1 and pn-2→pn-1), inward when negative.
//! - p2..pn-3 are always recomputed, onto one cubic curve from p1 to pn-2
//!   whose ends follow the end edges, at even steps of its parameter. See
//!   [`end_tangents`] for how long its handles are, and [`curve_ends`] for
//!   ends that point backward and runs that twist (ESR-11).
//! - Arc Approximation puts them at equal angles on a true circle arc
//!   instead, Tension and Depth ignored. Only a chain whose ends turn
//!   equally has such an arc; any other keeps the cubic curve, and so do
//!   twisted runs and backward ends (not measured, ER-Q03).
//! - Convergence welds p1..pn-2 into the one point where the two end edges
//!   would meet, and nothing else has any effect.
//! - Propagate relaxes parallel rows beside each chain the same way
//!   (`edge_relax_propagate`, ER-11).
//!
//! A chain whose end edges both run along the chord goes back onto a
//! straight line. Closed loops are relaxed by `edge_relax_loop` (an approved
//! deviation, ER-Q02) and have neither Convergence nor Arc Approximation
//! (ESR-03); branching selections are refused.
use super::edge_relax::EdgeRelaxOptions;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// Shortest end edge or chord (mesh units) the relax can work with.
const MIN_LENGTH: f64 = 1e-12;
/// The slack, per unit of direction or chord, in telling whether two ends
/// share a circle arc, an end points back, or a run is twisted. Well above rounding in a saved mesh, well below
/// any difference that shows.
const SAME_ARC: f64 = 1e-6;
/// Below this squared sine the two end edges count as parallel.
const PARALLEL_SINE2: f64 = 1e-9;
/// Below this angle (radians) an arc is drawn as its straight chord.
const STRAIGHT: f64 = 1e-9;

/// Relax every chain and closed loop in `chosen` (edge keys) by `offset`.
pub(crate) fn relax_chains(
    mesh: &Mesh,
    chosen: &BTreeSet<(u32, u32)>,
    offset: f64,
    options: &EdgeRelaxOptions,
) -> Result<Mesh> {
    let mut out = mesh.clone();
    let (chains, loops) = chains_and_loops(chosen)?;
    let mut welds = Vec::new();
    if options.convergence {
        for chain in &chains {
            welds.push(converged(mesh, chain)?);
        }
        super::edge_relax_propagate::converge_rows(mesh, &mut welds, &chains, options);
    } else {
        for chain in &chains {
            relax_chain(mesh, &mut out, chain, offset, options)?;
        }
        super::edge_relax_propagate::relax_rows(mesh, &mut out, &chains, options);
    }
    for ring in loops {
        super::edge_relax_loop::relax_loop(mesh, &mut out, &ring, options.strength())?;
    }
    if !welds.is_empty() {
        out = super::edge_commands::weld(&out, &welds, "Edge Relax")?.0;
    }
    out.validate()
        .map_err(|e| format!("Edge Relax produced an invalid mesh ({e}); nothing changed"))?;
    Ok(out)
}

/// Open chains and closed loops of points, each in order round it.
type ChainsAndLoops = (Vec<Vec<u32>>, Vec<Vec<u32>>);

/// The selected edges as open chains of points (end to end) and closed
/// loops (round once, the start not repeated).
pub(super) fn chains_and_loops(chosen: &BTreeSet<(u32, u32)>) -> Result<ChainsAndLoops> {
    let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(a, b) in chosen {
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    if next.values().any(|n| n.len() > 2) {
        return Err("Edge Relax needs chains of edges that don't branch".into());
    }
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let mut chains = Vec::new();
    for (&start, around) in &next {
        if around.len() != 1 || seen.contains(&start) {
            continue;
        }
        let mut chain = vec![start];
        let mut prev = None;
        while let Some(&w) = next[chain.last().unwrap()]
            .iter()
            .find(|&&w| Some(w) != prev)
        {
            prev = chain.last().copied();
            chain.push(w);
        }
        seen.extend(chain.iter().copied());
        chains.push(chain);
    }
    if chains.iter().any(|c| c.len() < 4) {
        return Err("Edge Relax needs three or more connected edges".into());
    }
    // Every point left over is on a closed loop (two selected edges each).
    let mut loops = Vec::new();
    for &start in next.keys() {
        if seen.contains(&start) {
            continue;
        }
        let mut ring = vec![start];
        let mut prev = None;
        while let Some(&w) = next[ring.last().unwrap()]
            .iter()
            .find(|&&w| Some(w) != prev && w != start)
        {
            prev = ring.last().copied();
            ring.push(w);
        }
        seen.extend(ring.iter().copied());
        loops.push(ring);
    }
    if loops.iter().any(|r| r.len() < 4) {
        return Err("Edge Relax needs four or more edges in a closed loop".into());
    }
    Ok((chains, loops))
}

/// Cubic Hermite point at `t` from `a` (tangent `m0`) to `b` (tangent `m1`).
pub(super) fn hermite(a: DVec3, m0: DVec3, b: DVec3, m1: DVec3, t: f64) -> DVec3 {
    let (t2, t3) = (t * t, t * t * t);
    a * (2. * t3 - 3. * t2 + 1.)
        + m0 * (t3 - 2. * t2 + t)
        + b * (-2. * t3 + 3. * t2)
        + m1 * (t3 - t2)
}

/// The inner ends of a run and the directions its curve has there.
struct Ends {
    a: DVec3,
    d0: DVec3,
    b: DVec3,
    d1: DVec3,
    /// The run is flat and neither end points back along the chord, the
    /// only kind Arc Approximation is measured on.
    plain: bool,
}

/// The curve's directions for a run whose inner ends `a` and `b` have their
/// end edges along the unit `u` (into the run) and `w` (out of it), `b`
/// being its last end (ESR-11, steps 1 and 2).
fn curve_ends(a: DVec3, u: DVec3, b: DVec3, w: DVec3) -> Ends {
    let chord = b - a;
    let (mut d0, mut d1, mut plain) = (u, w, true);
    // Twisted: the end lines pass each other. The first direction then aims
    // at the last line, where it comes nearest to the first.
    if let Some((near_first, near_last)) = closest_points(a, u, b, w)
        && near_first.distance(near_last) > SAME_ARC * chord.length()
    {
        plain = false;
        let aim = (near_last - a).normalize_or(u);
        d0 = if aim.dot(u) < 0. { -aim } else { aim };
    }
    for d in [&mut d0, &mut d1] {
        if d.dot(chord) < -SAME_ARC * chord.length() {
            *d = -*d;
            plain = false;
        }
    }
    Ends {
        a,
        d0,
        b,
        d1,
        plain,
    }
}

/// Where the line through `a` along the unit `u` and the one through `b`
/// along the unit `w` come nearest to each other: the point on each.
/// `None` when they are parallel.
fn closest_points(a: DVec3, u: DVec3, b: DVec3, w: DVec3) -> Option<(DVec3, DVec3)> {
    let r = a - b;
    let cos = u.dot(w);
    let sine2 = 1. - cos * cos;
    if sine2 <= PARALLEL_SINE2 {
        return None;
    }
    let s = (cos * w.dot(r) - u.dot(r)) / sine2;
    let t = (w.dot(r) - cos * u.dot(r)) / sine2;
    Some((a + u * s, b + w * t))
}

/// The curve's tangents at its two ends, scaled by `strength` (Tension ×
/// Depth).
///
/// With c the cosine of half the angle between the two directions, an end's
/// tangent is chord × cos(angle between the chord and the direction at the
/// OTHER end) × 2 / (c (1 + c)) (ESR-11, step 3). For ends that turn
/// equally this traces a circle arc; for a 90° corner it's 4/3 tan(22.5°)
/// × the other side's inset (ESR-02).
fn end_tangents(ends: &Ends, strength: f64) -> (DVec3, DVec3) {
    let (d0, d1) = (ends.d0, ends.d1);
    let chord = (ends.b - ends.a).length();
    let along = (ends.b - ends.a) / chord;
    let half = ((1. + d0.dot(d1)) * 0.5).max(0.).sqrt();
    // Both ends square to the chord, facing opposite ways: 0 / 0, whose
    // value on a half circle is 1.
    let share = |cos: f64| {
        if half > 2. * SAME_ARC { cos / half } else { 1. }
    };
    let size = chord * strength * 2. / (1. + half);
    (
        d0 * (size * share(d1.dot(along))),
        d1 * (size * share(d0.dot(along))),
    )
}

/// Point `t` (0..1 of the turn) of the circle arc from `a` to `b` that
/// leaves along the unit `d0` and arrives along the unit `d1`, or `None`
/// when no one circle does both (Arc Approximation, ESR-02).
fn arc_point(a: DVec3, d0: DVec3, b: DVec3, d1: DVec3, t: f64) -> Option<DVec3> {
    let chord = (b - a).length();
    let along = (b - a) / chord;
    let cos = d0.dot(along);
    // On a circle the two directions mirror each other about the chord.
    if (along * (2. * cos) - d0 - d1).length() > SAME_ARC {
        return None;
    }
    let half_turn = cos.clamp(-1., 1.).acos();
    let sine = half_turn.sin();
    if half_turn < STRAIGHT || sine < STRAIGHT {
        return Some(a.lerp(b, t));
    }
    let radius = chord / (2. * sine);
    // Towards the centre, square to `d0`.
    let inward = (along - d0 * cos) / sine;
    let turn = 2. * half_turn * t;
    Some(a + (d0 * turn.sin() + inward * (1. - turn.cos())) * radius)
}

/// A chain's end edges as unit directions along it, checked.
fn end_directions(mesh: &Mesh, chain: &[u32]) -> Result<(DVec3, DVec3)> {
    let n = chain.len();
    let p = |i: usize| mesh.vertices[chain[i] as usize];
    let (in_edge, out_edge) = (p(1) - p(0), p(n - 1) - p(n - 2));
    if in_edge.length() < MIN_LENGTH || out_edge.length() < MIN_LENGTH {
        return Err("Edge Relax: a chain ends in an edge with no length".into());
    }
    Ok((in_edge.normalize(), out_edge.normalize()))
}

/// `chain` with its last end last: the one whose end point has the higher
/// number, as in every measured case; what decides it in general isn't
/// known (ER-Q03). Only a twisted run's two ends are told apart.
fn oriented(chain: &[u32]) -> Vec<u32> {
    let mut chain = chain.to_vec();
    if chain.first() > chain.last() {
        chain.reverse();
    }
    chain
}

/// Whether Arc Approximation can do anything on `chain`.
pub(super) fn arc_applies(mesh: &Mesh, chain: &[u32]) -> bool {
    let p = |i: usize| mesh.vertices[chain[i] as usize];
    end_directions(mesh, chain).is_ok_and(|(u, w)| curve_ends(p(1), u, p(chain.len() - 2), w).plain)
}

/// Convergence (ESR-02): the points of `chain` to weld, all but its two
/// ends, and where: the point where the two end edges' lines meet, or
/// halfway between the inner ends when the end edges are parallel. When the
/// lines pass each other it's the last end's line, where it comes nearest
/// to the first's (ESR-11).
pub(super) fn converged(mesh: &Mesh, chain: &[u32]) -> Result<(Vec<u32>, DVec3)> {
    let chain = oriented(chain);
    let n = chain.len();
    let (u, w) = end_directions(mesh, &chain)?;
    let (a, b) = (
        mesh.vertices[chain[1] as usize],
        mesh.vertices[chain[n - 2] as usize],
    );
    let at = closest_points(a, u, b, w).map_or((a + b) * 0.5, |(_, on_last)| on_last);
    Ok((chain[1..n - 1].to_vec(), at))
}

/// Relax one open chain (four or more points) of `mesh` into `out`.
pub(super) fn relax_chain(
    mesh: &Mesh,
    out: &mut Mesh,
    chain: &[u32],
    offset: f64,
    options: &EdgeRelaxOptions,
) -> Result<()> {
    let chain = &oriented(chain);
    let n = chain.len();
    let p = |i: usize| mesh.vertices[chain[i] as usize];
    let (d0, d1) = end_directions(mesh, chain)?;
    if offset >= p(0).distance(p(1)) || offset >= p(n - 2).distance(p(n - 1)) {
        return Err("Edge Relax Offset reaches the end of the chain".into());
    }
    let axis = p(n - 2) - p(1);
    if axis.length() < MIN_LENGTH {
        return Err("Edge Relax: the chain's inner ends meet".into());
    }
    let (a, b) = (p(1) - d0 * offset, p(n - 2) + d1 * offset);
    if (b - a).dot(axis) <= 0. {
        return Err("Edge Relax Offset closes the chain".into());
    }
    let ends = curve_ends(a, d0, b, d1);
    let (m0, m1) = end_tangents(&ends, options.strength());
    let arc = options.arc_approximation && ends.plain;
    out.vertices[chain[1] as usize] = a;
    out.vertices[chain[n - 2] as usize] = b;
    for (k, &v) in chain.iter().enumerate().take(n - 2).skip(2) {
        let t = (k - 1) as f64 / (n - 3) as f64;
        let arc = arc.then(|| arc_point(a, d0, b, d1, t)).flatten();
        out.vertices[v as usize] = arc.unwrap_or_else(|| hermite(a, m0, b, m1, t));
    }
    Ok(())
}
