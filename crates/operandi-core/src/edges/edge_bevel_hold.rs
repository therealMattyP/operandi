//! Edge Bevel's Auto Weld (the maintainer, 2026-12-31): the whole bevel stops
//! growing where its new points first meet, and the points that met become
//! one, as with Polygon Bevel's Auto Weld (BAW-01) and Edge Chamfer's Stop At
//! Edge (CSE-04, CSE-06). The typed Inset keeps its value; only the shape is
//! held (CSE-05). Edge Bevel has no such option in the reference, so the rule
//! is carried over from those two rather than measured.
//!
//! Two things use up the room a bevel has:
//! * a point reaches the far end of the unselected edge it slides along, or
//!   the point sliding toward it from there;
//! * a polygon beside the strips has nothing left: its sides have reached
//!   each other. Small rounds that close to a point on the way
//!   (`close_rounds`) don't count, as they don't without Auto Weld.
//!
//! This file only finds that width. The joining is `join_met` in
//! `edge_bevel_junctions.rs`.
use crate::Mesh;
use crate::edge_bevel::EdgeBevelSettings;
use crate::edges::edge_bevel_junctions::{SidePoints, Strips};
use std::collections::BTreeSet;

/// The width tried first, as a share of the shortest edge at a bevelled
/// point: small enough that no point has run out of room yet.
const SMALL: f64 = 1e-3;

/// Where the steps toward the wanted width start, as a share of that edge,
/// and how much wider each one is.
const FIRST_STEP: f64 = 0.1;
const STEP: f64 = 1.2;

/// Halvings of the width when a polygon closes up: enough to reach the
/// precision of the numbers themselves.
const HALVINGS: u32 = 52;

/// The settings with the width held where the bevel's points meet, or `None`
/// when nothing needs holding.
pub(crate) fn held(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
    what: &str,
) -> Option<EdgeBevelSettings> {
    if settings.chamfer || !settings.options.auto_weld || settings.width <= 0. {
        return None;
    }
    // A selection that can't be bevelled is refused by the bevel itself.
    let mut facts = Strips::new(mesh, selected, settings, weights, what, None).ok()?;
    let mut points = SidePoints::of(mesh);
    let width = limit(&mut facts, &mut points, settings.width)?;
    (width < settings.width).then(|| EdgeBevelSettings {
        width,
        ..settings.clone()
    })
}

/// The width, at most `wanted`, where the bevel runs out of room.
fn limit(facts: &mut Strips, points: &mut SidePoints, wanted: f64) -> Option<f64> {
    let touched = facts.touched.clone();
    let small = (SMALL * shortest_edge(facts)).min(wanted);
    if small <= 0. {
        return None;
    }
    facts.width = small;
    points.lay(facts, &touched).ok()?;
    let along = points.along_edges(facts);
    // Every point moves in a straight line with the width, so one try tells
    // where each arrives.
    let edges = (along.iter())
        .map(|(&(v, s), t)| t + along.get(&(s, v)).copied().unwrap_or(0.).max(0.))
        .filter(|&used| used > 0.)
        .map(|used| small / used)
        .fold(f64::INFINITY, f64::min);
    // A polygon that is no use even at a small width (it crossed itself
    // before the bevel, say) tells nothing about where to stop.
    let beside: BTreeSet<usize> = facts.face_of.values().copied().collect();
    let sound: Vec<usize> = (beside.into_iter())
        .filter(|&f| !used_up(facts, points, f))
        .collect();
    // A falloff can have a polygon close up, open again once its short side
    // has gone, and close for good. Only the first time counts, whatever the
    // width typed, so the steps up to it don't depend on that width.
    let most = wanted.min(edges);
    let mut fits = small;
    let mut over = (FIRST_STEP * shortest_edge(facts)).max(small);
    let mut closing: Vec<usize> = loop {
        over = over.min(most);
        facts.width = over;
        points.lay(facts, &touched).ok()?;
        let closed: Vec<usize> = (sound.iter().copied())
            .filter(|&f| used_up(facts, points, f))
            .collect();
        if !closed.is_empty() {
            break closed;
        }
        if over >= most {
            return Some(most);
        }
        fits = over;
        over *= STEP;
    };
    for _ in 0..HALVINGS {
        let middle = (fits + over) / 2.;
        if middle <= fits || middle >= over {
            break;
        }
        // Only the polygons that closed by then matter from here on.
        let around: BTreeSet<u32> = (closing.iter())
            .flat_map(|&f| facts.mesh.faces[f].vertices.iter().copied())
            .filter(|v| touched.contains(v))
            .collect();
        facts.width = middle;
        points.lay(facts, &around).ok()?;
        let closed: Vec<usize> = (closing.iter().copied())
            .filter(|&f| used_up(facts, points, f))
            .collect();
        if closed.is_empty() {
            fits = middle;
        } else {
            over = middle;
            closing = closed;
        }
    }
    Some(fits)
}

/// The shortest edge at a bevelled point.
fn shortest_edge(facts: &Strips) -> f64 {
    (facts.corners.iter())
        .flat_map(|(&v, fan)| fan.iter().map(move |c| (v, c.next)))
        .map(|(v, s)| facts.p(v).distance(facts.p(s)))
        .fold(f64::INFINITY, f64::min)
}

/// Whether polygon `face`, beside a strip, has nothing left at this width: a
/// side next to a strip runs backwards, a corner has left the polygon, or its
/// outline crosses itself.
fn used_up(facts: &Strips, points: &SidePoints, face: usize) -> bool {
    let r = &facts.mesh.faces[face].vertices;
    let n = r.len();
    let turned_back = (0..n).any(|k| {
        let (a, b) = (r[k], r[(k + 1) % n]);
        if !facts.is_sel(a, b) {
            return false;
        }
        let side = facts.p(b) - facts.p(a);
        let start = points.side_end(face, a, r[(k + n - 1) % n]);
        let end = points.side_end(face, b, r[(k + 2) % n]);
        let now = end.unwrap_or(facts.p(b)) - start.unwrap_or(facts.p(a));
        now.dot(side) < 0.
    });
    turned_back || points.leaves(facts, face) || points.crosses(facts, face)
}
