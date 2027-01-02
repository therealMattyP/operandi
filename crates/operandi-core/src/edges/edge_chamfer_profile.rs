//! A profile from the shared library across an Edge Chamfer strip
//! (CPF-01..30, measured 2026-12-28; answers PR-Q02, issue #2652).
//!
//! The profile stands on the strip itself: its height goes by the strip's
//! width, at right angles to the straight line between the strip's borders,
//! toward the side the polygons face. How far the surface bends across the
//! edge plays no part, so it stands out on a flat wall too.
//!
//! Edge Bevel lays its profile out differently
//! ([`strip_profile`](crate::edge_bevel::strip_profile)): only Edge Chamfer
//! was measured. Where that layout would come out flat, on edges that don't
//! bend at all, the Edge Bevel tool uses this one ([`on_flat_wall`]; the
//! maintainer, 2027-01-02: Edge Chamfer's options move there). Open points are
//! in `docs/questions/edge-chamfer-profile.md`.
use crate::Mesh;
use crate::edge_bevel::{EdgeBevelOptions, EdgeBevelShape};
use crate::topology::edge_key;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// CPF-24, a deliberate difference: ends whose heights differ by less than
/// this share of the profile's length are level, so a dip stays a dip. The
/// reference turns such a profile round for the last digit of a saved file.
const LEVEL: f64 = 1e-6;

/// The picked profile over a strip 1 wide: `x` along it from border to
/// border, `y` out of it, one entry for each of the profile's points
/// (CPF-12). `None` without a profile, with a Shape other than Round
/// (CPF-13), or when the profile's ends don't lie apart.
pub(crate) fn laid(options: &EdgeBevelOptions) -> Option<Vec<DVec2>> {
    let pick = &options.profile;
    let shape = pick.shape.as_ref()?;
    if options.shape != EdgeBevelShape::Round {
        return None;
    }
    let mut points = shape.points();
    if shape.shape().map(|s| s.group()) == Some(crate::ProfileGroup::Grooves) {
        // The library draws its grooves with the depth upward.
        for q in &mut points {
            q.y = -q.y;
        }
    }
    let low = points.iter().copied().reduce(DVec2::min)?;
    let size = points.iter().copied().reduce(DVec2::max)? - low;
    if size.x <= 0. {
        return None;
    }
    // CPF-23: read a profile that ends lower than it starts from its end.
    if points.last()?.y - points.first()?.y < -LEVEL * size.x {
        points.reverse();
    }
    // CPF-21: squeezed into a box of 1 x 1, then tilted until both ends lie
    // on the strip's borders. The height gets its proportion back after.
    let squeezed = |q: DVec2| {
        let y = if size.y > 0. {
            (q.y - low.y) / size.y
        } else {
            0.
        };
        DVec2::new((q.x - low.x) / size.x, y)
    };
    let first = squeezed(*points.first()?);
    let line = squeezed(*points.last()?) - first;
    let length = line.length();
    if length < 1e-9 {
        return None;
    }
    let mut laid: Vec<DVec2> = points
        .iter()
        .map(|&q| {
            let r = squeezed(q) - first;
            DVec2::new(
                r.dot(line) / (length * length),
                line.perp_dot(r) / length * (size.y / size.x),
            )
        })
        .collect();
    if pick.reverse_direction {
        laid.reverse();
        for q in &mut laid {
            q.x = 1. - q.x;
        }
    }
    if pick.reverse_inset {
        for q in &mut laid {
            q.y = -q.y;
        }
    }
    Some(laid)
}

/// Two polygons are one flat wall when their normals are this close (about
/// half a degree).
const FLAT: f64 = 1e-2;

/// The profile for the Edge Bevel tool where every selected edge runs across
/// a flat wall; `None` otherwise, and for a Mesh Stack step, so saved scenes
/// keep their look.
pub(crate) fn on_flat_wall(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    options: &EdgeBevelOptions,
) -> Option<Vec<DVec2>> {
    if options.stack_step || options.profile.shape.is_none() {
        return None;
    }
    let mut first: BTreeMap<(u32, u32), DVec3> = BTreeMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        let ring = &face.vertices;
        for i in 0..ring.len() {
            let edge = edge_key(ring[i], ring[(i + 1) % ring.len()]);
            if !selected.contains(&edge) {
                continue;
            }
            let normal = mesh.normal(f).normalize_or_zero();
            match first.get(&edge) {
                None => _ = first.insert(edge, normal),
                Some(other) if other.distance(normal) < FLAT => {}
                Some(_) => return None,
            }
        }
    }
    // Edge Bevel has the profile replace Edge Shape.
    laid(&EdgeBevelOptions {
        shape: EdgeBevelShape::Round,
        ..options.clone()
    })
}

/// One strip's end at a point, for [`rows`].
pub(crate) struct End {
    /// Along the strip, and the way its two polygons face (their middle).
    pub along: DVec3,
    pub out: DVec3,
}

/// The rows strictly between the borders `a` and `b` where `end`'s strip
/// ends, or turns into the strip `next`, with `depth` in percent (CPF-10).
pub(crate) fn rows(
    laid: &[DVec2],
    (a, b): (DVec3, DVec3),
    end: &End,
    next: Option<&End>,
    depth: f64,
) -> Vec<DVec3> {
    let across = |e: &End| {
        let along = e.along.normalize_or_zero();
        (b - a) - along * (b - a).dot(along)
    };
    // CPF-02: the strip's own width, not the longer line of a slanted end.
    // CPF-06: at a bend the same height, midway between the two strips.
    let (line, width, out) = match next {
        Some(n) => (
            b - a,
            (across(end).length() + across(n).length()) / 2.,
            end.out.normalize_or_zero() + n.out.normalize_or_zero(),
        ),
        None => (across(end), across(end).length(), end.out),
    };
    let line = line.normalize_or_zero();
    let up = (out - line * out.dot(line)).normalize_or_zero();
    laid[1..laid.len() - 1]
        .iter()
        .map(|q| a.lerp(b, q.x) + up * (q.y * width * depth / 100.))
        .collect()
}

/// The strips, by [`edge_key`], whose profile starts on the side of the
/// polygon that runs along the edge from its higher point to its lower one.
/// Strips in one chain all start on the same side, the one away from the
/// chain's first polygon (CPF-30). `next(v, other)` is the edge that carries
/// on from `other`→`v`, by its far point; `face(a, b)` the polygon that runs
/// from `a` to `b`.
pub(crate) fn starts_on_second(
    selected: &BTreeSet<(u32, u32)>,
    next: impl Fn(u32, u32) -> Option<u32>,
    face: impl Fn(u32, u32) -> usize,
) -> BTreeSet<(u32, u32)> {
    let mut left = selected.clone();
    let mut second = BTreeSet::new();
    while let Some((x, y)) = left.pop_first() {
        // The chain as edges that all run the same way.
        let mut chain = vec![(x, y)];
        let (mut from, mut at) = (x, y);
        while let Some(far) = next(at, from).filter(|&far| left.remove(&edge_key(at, far))) {
            chain.push((at, far));
            (from, at) = (at, far);
        }
        let (mut from, mut at) = (y, x);
        while let Some(far) = next(at, from).filter(|&far| left.remove(&edge_key(at, far))) {
            chain.push((far, at));
            (from, at) = (at, far);
        }
        let first_of = |side: &dyn Fn(u32, u32) -> usize| {
            chain.iter().map(|&(a, b)| side(a, b)).min().unwrap_or(0)
        };
        let starts_left = first_of(&|a, b| face(b, a)) < first_of(&|a, b| face(a, b));
        second.extend(
            chain
                .iter()
                .filter(|&&(a, b)| (a < b) != starts_left)
                .map(|&(a, b)| edge_key(a, b)),
        );
    }
    second
}
