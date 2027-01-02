//! Edge Bevel / Edge Chamfer construction
//! (specifications/edge-bevel-chamfer-2026-11-02, EBC-J/P/B3), including ends
//! at interior points (new-point-uvs UVN-T-01) and on open borders
//! (EBC-B3-06).
//!
//! Every point touched by a selected edge is removed. Around it:
//! * each unselected edge that shares a polygon corner with a selected edge
//!   gets a point `width` along it (Inset) or far enough along it that the
//!   strip stays `width` from that selected edge (Chamfer, Parallel). Edge
//!   Bevel also slides along the other edges at the point; Edge Chamfer keeps
//!   the point there (EBC-B3-06's interior end);
//! * each polygon corner between two selected edges gets the point where the
//!   two offsets meet;
//! * polygons keep their corners there (a corner with no selected edge takes
//!   the points on both of its edges, with the profile between them when they
//!   are the two ends of one strip);
//! * each selected edge becomes a strip, rounded by `rows`;
//! * whatever opening is left around the point is closed: a corner patch of
//!   quads where strips with two or more rows meet (EBC-J-05, EBC-B3-04), one
//!   polygon otherwise (a triangle at three selected edges, an end triangle
//!   at an interior point). Openings on an open border stay open.
use crate::corner_uv::{UvRows, corner_uv, lerp, records_from_uvs};
use crate::edge_bevel::{
    CornerPattern, EdgeBevelMode, EdgeBevelResult, EdgeBevelSettings, EdgeBevelShape, EdgeEnd,
};
use crate::edges::edge_bevel_corner_surface::CornerSurface;
use crate::edges::edge_bevel_flat;
use crate::edges::edge_bevel_folds::{NewPoints, close_folds};
use crate::edges::edge_chamfer_mitering::{Ahead, Around, Outline};
use crate::edges::edge_chamfer_profile;
use crate::topology::edge_key;
use crate::{Face, Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

/// A linear combination of points (weights may be negative).
pub(super) type Comb = Vec<(u32, f64)>;

/// How a new point was made, for its UVs.
#[derive(Clone)]
pub(super) enum Def {
    /// `t` of the way from `v` to `s` along an edge. `flat` is how polygons
    /// at `v` in the same plane but not on that edge see it, each with its
    /// other edge's far point, where they became corners of it too.
    Edge {
        v: u32,
        s: u32,
        t: f64,
        flat: Vec<(Seen, u32)>,
    },
    /// Inside `face`: `v` + `ta`·(`a` − `v`) + `tb`·(`b` − `v`). A point
    /// pushed off the unselected edge `v`–`b` is a corner of the polygon
    /// across that edge too: `across` is how that one sees it.
    Inside {
        face: usize,
        v: u32,
        a: u32,
        b: u32,
        ta: f64,
        tb: f64,
        across: Option<Seen>,
    },
    /// Off the unselected edge `v`–`s` that splits a flat surface, seen from
    /// both polygons on it, the one the point lies in first: `v` +
    /// `ta`·(`a` − `v`) + `tb`·(`s` − `v`) in each. With one polygon alone,
    /// the other's corner had no UV or other corner value left.
    OffSplit { v: u32, s: u32, seen: [Seen; 2] },
    /// A profile row `t` of the way from `first` to `last`.
    Row { first: u32, last: u32, t: f64 },
    /// A corner-patch point: the same combination of other points' UVs as
    /// of their positions (EBC-B3-05: this reproduces the measured even
    /// patch centre).
    Blend(Comb),
}

/// A point in the frame of polygon `face`'s two edges at a corner, the one
/// toward `a` and a split edge ([`Def::OffSplit`]).
#[derive(Clone, Copy)]
pub(super) struct Seen {
    face: usize,
    a: u32,
    ta: f64,
    tb: f64,
}

/// A per-corner value carried onto new points: UVs, corner weights and
/// colors (and each component of a typed map).
pub(crate) trait CornerValue:
    Copy
    + std::ops::Add<Output = Self>
    + std::ops::Sub<Output = Self>
    + std::ops::Mul<f64, Output = Self>
{
    const ZERO: Self;
    fn towards(self, other: Self, t: f64) -> Self {
        self + (other - self) * t
    }
}
impl CornerValue for DVec2 {
    const ZERO: Self = DVec2::ZERO;
    fn towards(self, other: Self, t: f64) -> Self {
        // The same arithmetic UVs always used (`corner_uv::lerp`).
        self.lerp(other, t)
    }
}
impl CornerValue for f64 {
    const ZERO: Self = 0.;
}
impl CornerValue for glam::DVec4 {
    const ZERO: Self = glam::DVec4::ZERO;
}
impl CornerValue for DVec3 {
    const ZERO: Self = DVec3::ZERO;
}

/// Point map values for the new points `first..end`, made from the old
/// points' values the way each point was made (none where a value it needs
/// is missing).
fn new_point_values<T: CornerValue>(
    defs: &BTreeMap<u32, Def>,
    first: u32,
    end: u32,
    values: &BTreeMap<u32, T>,
) -> Vec<(u32, T)> {
    if values.is_empty() {
        return Vec::new();
    }
    (first..end)
        .filter_map(|id| Some((id, point_value(defs, id, values)?)))
        .collect()
}

/// A point has one value whatever the polygon, so each point a row or a
/// corner patch is made from is read in a polygon it lies in. Read in one
/// polygon for all of them, the rows and the patch at a corner lost theirs.
fn point_value<T: CornerValue>(
    defs: &BTreeMap<u32, Def>,
    id: u32,
    values: &BTreeMap<u32, T>,
) -> Option<T> {
    let face = match defs.get(&id) {
        Some(&Def::Row { first, last, t }) => {
            let ends = [first, last].map(|end| point_value(defs, end, values));
            return mix(ends[0], ends[1], t);
        }
        Some(Def::Blend(comb)) => {
            return comb.iter().try_fold(T::ZERO, |sum, &(from, w)| {
                Some(sum + point_value(defs, from, values)? * w)
            });
        }
        Some(&Def::Inside { face, .. }) => face,
        Some(Def::OffSplit { seen, .. }) => seen[0].face,
        Some(Def::Edge { .. }) | None => 0,
    };
    value_in(&|_, v| values.get(&v).copied(), defs, face, id)
}

/// A source polygon's value at one of its points.
type Lookup<'a, T> = &'a dyn Fn(usize, u32) -> Option<T>;

fn mix<T: CornerValue>(a: Option<T>, b: Option<T>, t: f64) -> Option<T> {
    Some(a?.towards(b?, t))
}

fn uv_in(
    mesh: &Mesh,
    rows: &UvRows,
    defs: &BTreeMap<u32, Def>,
    face: usize,
    id: u32,
) -> Option<DVec2> {
    value_in(&|f, v| corner_uv(mesh, rows, f, v), defs, face, id)
}

/// The value of point `id` inside source polygon `face`, from the polygon's
/// own corner values and how the point was made.
fn value_in<T: CornerValue>(
    get: Lookup<T>,
    defs: &BTreeMap<u32, Def>,
    face: usize,
    id: u32,
) -> Option<T> {
    match defs.get(&id) {
        None => get(face, id),
        Some(&Def::Edge { v, s, t, ref flat }) => {
            mix(get(face, v), get(face, s), t).or_else(|| {
                let &(seen, b) = flat.iter().find(|(seen, _)| seen.face == face)?;
                in_corner(get, v, b, seen)
            })
        }
        Some(&Def::Inside {
            face: f,
            v,
            a,
            b,
            ta,
            tb,
            across,
        }) => {
            if f != face {
                // A point placed inside one polygon that lands on one of
                // its edges (where the strip turns round a
                // fold of the solid) is also on the polygon across that
                // edge: read it there along the edge.
                const ON: f64 = 1e-9;
                return if tb.abs() < ON {
                    mix(get(face, v), get(face, a), ta)
                } else if ta.abs() < ON {
                    mix(get(face, v), get(face, b), tb)
                } else {
                    in_corner(get, v, b, across.filter(|x| x.face == face)?)
                };
            }
            let (o, pa, pb) = (get(f, v)?, get(f, a)?, get(f, b)?);
            Some(o + (pa - o) * ta + (pb - o) * tb)
        }
        Some(&Def::OffSplit { v, s, seen }) => {
            in_corner(get, v, s, seen.into_iter().find(|x| x.face == face)?)
        }
        Some(&Def::Row { first, last, t }) => mix(
            value_in(get, defs, face, first),
            value_in(get, defs, face, last),
            t,
        ),
        Some(Def::Blend(comb)) => comb.iter().try_fold(T::ZERO, |sum, &(id, w)| {
            Some(sum + value_in(get, defs, face, id)? * w)
        }),
    }
}

/// The value of a point seen from a polygon's corner at `v`, whose edge
/// there toward `s` isn't selected.
fn in_corner<T: CornerValue>(get: Lookup<T>, v: u32, s: u32, seen: Seen) -> Option<T> {
    let Seen { face, a, ta, tb } = seen;
    let (o, pa, ps) = (get(face, v)?, get(face, a)?, get(face, s)?);
    Some(o + (pa - o) * ta + (ps - o) * tb)
}

/// UV of a point on a new strip or end polygon: its value in a source
/// polygon it lies on (the one given first when it lies on several).
fn uv_on(
    mesh: &Mesh,
    rows: &UvRows,
    defs: &BTreeMap<u32, Def>,
    homes: &[usize],
    id: u32,
) -> Option<DVec2> {
    value_on(&|f, v| corner_uv(mesh, rows, f, v), mesh, defs, homes, id)
}

/// [`uv_on`] for any corner value.
fn value_on<T: CornerValue>(
    get: Lookup<T>,
    mesh: &Mesh,
    defs: &BTreeMap<u32, Def>,
    homes: &[usize],
    id: u32,
) -> Option<T> {
    match defs.get(&id) {
        Some(&Def::Row { first, last, t }) => mix(
            value_on(get, mesh, defs, homes, first),
            value_on(get, mesh, defs, homes, last),
            t,
        ),
        Some(Def::Blend(comb)) => comb.iter().try_fold(T::ZERO, |sum, &(id, w)| {
            Some(sum + value_on(get, mesh, defs, homes, id)? * w)
        }),
        Some(&Def::Inside { face, .. }) => value_in(get, defs, face, id),
        Some(Def::OffSplit { seen, .. }) => {
            let home = seen.iter().find(|x| homes.contains(&x.face));
            value_in(get, defs, home.unwrap_or(&seen[0]).face, id)
        }
        Some(&Def::Edge { v, s, .. }) => {
            let on = |f: usize| {
                mesh.faces[f].vertices.contains(&v) && mesh.faces[f].vertices.contains(&s)
            };
            let face = homes
                .iter()
                .copied()
                .find(|&f| on(f))
                .or_else(|| (0..mesh.faces.len()).find(|&f| on(f)))?;
            value_in(get, defs, face, id)
        }
        None => homes.iter().find_map(|&f| get(f, id)),
    }
}

/// UV of a strip point in the frame of the strip's side `f2`: its value in
/// `f2` where it lies on `f2`, otherwise its value in `f1` carried across the
/// selected edge `x`–`y` by the map that takes `f1`'s UVs of `x` and `y` to
/// `f2`'s (a shift at a plain seam; also turns and scales a rotated island).
fn strip_uv(
    mesh: &Mesh,
    rows: &UvRows,
    defs: &BTreeMap<u32, Def>,
    (x, y): (u32, u32),
    f1: usize,
    f2: usize,
    id: u32,
) -> Option<DVec2> {
    match defs.get(&id) {
        Some(&Def::Row { first, last, t }) => lerp(
            strip_uv(mesh, rows, defs, (x, y), f1, f2, first),
            strip_uv(mesh, rows, defs, (x, y), f1, f2, last),
            t,
        ),
        Some(Def::Blend(comb)) => comb.iter().try_fold(DVec2::ZERO, |sum, &(c, w)| {
            Some(sum + strip_uv(mesh, rows, defs, (x, y), f1, f2, c)? * w)
        }),
        _ => uv_in(mesh, rows, defs, f2, id).or_else(|| {
            let z = uv_in(mesh, rows, defs, f1, id)?;
            let (a1, b1) = (corner_uv(mesh, rows, f1, x)?, corner_uv(mesh, rows, f1, y)?);
            let (a2, b2) = (corner_uv(mesh, rows, f2, x)?, corner_uv(mesh, rows, f2, y)?);
            let (d1, d2) = (b1 - a1, b2 - a2);
            if d1.length_squared() < 1e-24 {
                return Some(z + (a2 - a1));
            }
            // Complex ratio d2 / d1: the turn and scale between the frames.
            let r = DVec2::new(d2.x * d1.x + d2.y * d1.y, d2.y * d1.x - d2.x * d1.y)
                / d1.length_squared();
            let q = z - a1;
            Some(a2 + DVec2::new(r.x * q.x - r.y * q.y, r.x * q.y + r.y * q.x))
        }),
    }
}

/// UV of a point on an Edge Bevel end polygon (UVN-T-01): a point slid
/// along an edge from removed point `v` keeps the UV interpolated along that
/// edge only when every polygon on the edge carries `v`'s continuous UV;
/// next to a seam it takes `v`'s continuous UV instead (measured: two of
/// the end triangle's corners). `None` for other points and points at a
/// fold, which follow [`uv_on`].
fn end_uv(
    mesh: &Mesh,
    rows: &UvRows,
    points: Option<&BTreeMap<u32, DVec2>>,
    defs: &BTreeMap<u32, Def>,
    corners: &BTreeMap<u32, Vec<Corner>>,
    flat_at: &dyn Fn(u32) -> bool,
    id: u32,
) -> Option<Option<DVec2>> {
    if let Some(&Def::Edge { v, s, .. }) = defs.get(&id)
        && let Some(fan) = corners.get(&v)
        && flat_at(v)
    {
        let at = |f: usize| corner_uv(mesh, rows, f, v);
        let continuous =
            crate::corner_uv::continuous_uv(points, v, fan.iter().map(|c| (c.face, at(c.face))));
        let sides = fan.iter().filter(|c| c.prev == s || c.next == s);
        if !sides
            .clone()
            .all(|c| crate::corner_uv::is_continuous(at(c.face), continuous))
        {
            return Some(continuous);
        }
    }
    None
}

/// Where the round profile between side points `a` and `b` turns: a point
/// on the selected edge from `v` toward `other`.
///
/// The forum's oval-corner report (2026-11-27): the corner used to sit
/// level with the midpoint of `a` and `b`. Where the two side points sit at
/// different places along the edge (slid along slanted side edges, as at a
/// hexagon's corner), it was then nearer one side than
/// the other and the profile came out as a lopsided oval. Now it is the
/// point on the edge as far from `a` as from `b` (at a plain end where both
/// slid the same distance, the old point itself), so the profile is a true
/// circular arc tangent to both sides; the arc's plane leans a little along
/// the edge. Where that point is far from the side points (they're level
/// but at unequal distances from the edge, so no such circle exists), it
/// keeps the midpoint level and [`profile`] draws the roundest curve that
/// fits, an elliptic arc.
///
/// `at_point` (Edge Bevel, EBC-Q-RND1 answered 2026-11-28; a tester's
/// tapered Y, 2026-12-03): both side points slid from `v` itself, and the
/// profile turns about `v`: the quarter circle stretched to the two
/// distances (round when they're equal), unless the surface is flat across
/// the edge. So where the edge slants into a flat cap, the round stays in
/// the cap instead of turning about a point off it.
fn profile_corner(v: DVec3, other: DVec3, a: DVec3, b: DVec3, at_point: bool) -> DVec3 {
    let axis = (other - v).normalize_or_zero();
    let (ra, rb) = (a - v, b - v);
    let level = ((a + b) / 2. - v).dot(axis);
    let (sa, sb) = (ra.dot(axis), rb.dot(axis));
    // Side points level along the edge (a straight end, or where three
    // strips meet, EBC-B3-04) keep the measured corner level with them.
    if at_point && (sa - sb).abs() > 1e-9 * (ra.length() + rb.length()) {
        // The fold across the edge: the side points' directions seen along
        // the edge (a flat surface folds 0° however far along they slid).
        let across = |r: DVec3| (r - axis * r.dot(axis)).normalize_or_zero();
        let (ua, ub) = (across(ra), across(rb));
        let fold = std::f64::consts::PI - ua.dot(ub).clamp(-1., 1.).acos();
        if fold > 1e-3 {
            return v;
        }
    }
    // Distances from the edge line: how far the side points are from it.
    let (ha, hb) = ((ra - axis * sa).length(), (rb - axis * sb).length());
    let reach = ha.max(hb);
    let even = if (sa - sb).abs() > 1e-12 * reach.max(1e-300) {
        // |a - c| = |b - c| for c = v + axis s.
        Some((ra.length_squared() - rb.length_squared()) / (2. * (sa - sb)))
    } else {
        None
    };
    // Lean the profile at most half its reach from the side points' level:
    // beyond that the strip would twist more than it gains in roundness.
    // Less where the surface hardly folds across the edge, none where it is
    // flat: there the profile is the straight chord, and a leaning corner
    // would bend it sideways within the surface.
    let (ua, ub) = (
        (a - (v + axis * level)).normalize_or_zero(),
        (b - (v + axis * level)).normalize_or_zero(),
    );
    let fold = std::f64::consts::PI - ua.dot(ub).clamp(-1., 1.).acos();
    let lean = 0.5 * reach * (fold / std::f64::consts::FRAC_PI_2).min(1.);
    let s = match even {
        Some(s) if (s - level).abs() <= lean && fold > 1e-3 => s,
        _ => level,
    };
    v + axis * s
}

/// Profile rows strictly between `q1` and `q2` around `corner`: equal angles
/// on the arc tangent to both sides (EBC-P-01), offset from the chord scaled
/// by `depth` percent (EBC-P-03); a rational arc for unequal sides. With
/// `square` there is one row, at the corner (EBC-P-02, EBC-B3-08).
pub(crate) fn profile(
    corner: DVec3,
    q1: DVec3,
    q2: DVec3,
    rows: u32,
    depth: f64,
    square: bool,
    shaped: Option<&[glam::DVec2]>,
) -> Vec<DVec3> {
    let toward = |round: DVec3| {
        let chord = q2 - q1;
        let along = (round - q1).dot(chord) / chord.length_squared().max(1e-300);
        let foot = q1 + chord * along;
        foot + (round - foot) * (depth / 100.)
    };
    if square {
        // EBS-03: Depth doesn't flatten Square or Sharp.
        return vec![corner];
    }
    if let Some(graph) = shaped {
        // PR-21: the picked profile in the frame of the two sides, (1, 0)
        // being the far corner of their parallelogram; Depth blends it
        // with the flat chord as it does the round.
        let (a, b) = (q1 - corner, q2 - corner);
        return graph[1..graph.len() - 1]
            .iter()
            .map(|g| toward(q1 + b * g.x - a * g.y))
            .collect();
    }
    let (u, w) = (
        (q1 - corner).normalize_or_zero(),
        (q2 - corner).normalize_or_zero(),
    );
    let (d1, d2) = (q1.distance(corner), q2.distance(corner));
    let half = u.dot(w).clamp(-1., 1.).acos() / 2.;
    let arc =
        ((d1 - d2).abs() <= 1e-9 * d1.max(d2) && half > 1e-6 && half.cos() > 1e-6).then(|| {
            let center = corner + (u + w).normalize() * (d1 / half.cos());
            (center, q1 - center, q2 - center)
        });
    // Unequal sides: no circle touches both sides at q1 and q2, so the
    // rows go on the same arc stretched to fit (an ellipse tangent to both
    // sides at q1 and q2), at the stretched arc's equal angles. A point at
    // angle φ on a circular arc of half-angle α (from -α at q1 to α at q2)
    // is corner + λ1 (q1 - corner) + λ2 (q2 - corner) with the λs below,
    // whatever the side lengths, so unequal sides give the stretched arc.
    // It used to be a rational curve weighted cos(θ/2) for the corner's
    // angle θ (right only at 90°) with rows at even curve steps, so other
    // corners came out pointed or flat (the forum's oval corners,
    // 2026-11-27).
    let alpha = std::f64::consts::FRAC_PI_2 - half;
    (1..rows)
        .map(|k| {
            let t = k as f64 / rows as f64;
            if let Some((center, a0, a1)) = arc {
                let axis = a0.cross(a1).normalize_or_zero();
                toward(center + glam::DQuat::from_axis_angle(axis, a0.angle_between(a1) * t) * a0)
            } else if alpha > 1e-6 && alpha < std::f64::consts::FRAC_PI_2 - 1e-6 {
                let phi = alpha * (2. * t - 1.);
                let (sa, ca) = alpha.sin_cos();
                let sum = (1. - phi.cos() * ca) / (sa * sa);
                let diff = phi.sin() / sa;
                let (l1, l2) = ((sum - diff) / 2., (sum + diff) / 2.);
                toward(corner + (q1 - corner) * l1 + (q2 - corner) * l2)
            } else {
                // Sides in line (or folded flat): the old rational curve,
                // which keeps its rows where they always were.
                let weight = ((1. + u.dot(w)).max(0.) * 0.5).sqrt();
                let s = 1. - t;
                let chord = q1.lerp(q2, t);
                let curve = (q1 * s * s + corner * (2. * weight * s * t) + q2 * t * t)
                    / (s * s + 2. * weight * s * t + t * t);
                chord.lerp(curve, depth / 100.)
            }
        })
        .collect()
}

/// How a strip's profile rows are drawn: [`profile`]'s settings, and
/// whether both side points slid from the old point ([`profile_corner`]).
struct RowShape<'a> {
    rows: u32,
    depth: f64,
    square: bool,
    shaped: Option<&'a [glam::DVec2]>,
    at_point: bool,
    /// The strip's single end lies in one flat end polygon (a cap) with
    /// both side points: the round turns about the old point so it stays
    /// in that polygon ([`end_in_cap`]).
    in_cap: bool,
    /// Where [`CORNER_STRIPS`] or more meet: how far along the strip's own
    /// edge the sides of its round meet, which is where Square's middle row
    /// ends (EBQ-02, research 2026-12-14). It is the Inset, whatever the
    /// corner's angles and the side points' levels (EBK-19).
    corner_slide: Option<f64>,
}

/// From this many strips on, a point is a corner whose Square middle rows
/// stop short of it (EBQ-01..05); two strips just pass through.
const CORNER_STRIPS: usize = 3;

/// The one other selected edge at `v`'s point when exactly two selected
/// edges meet there (a strip turning a corner), its far point; `None` at a
/// strip's open end or where three or more strips meet.
fn turn_partner(fan: &[Corner], other: u32, is_sel: impl Fn(u32) -> bool) -> Option<u32> {
    let mut found: Vec<u32> = fan
        .iter()
        .flat_map(|c| [c.prev, c.next])
        .filter(|&s| is_sel(s))
        .collect();
    found.sort_unstable();
    found.dedup();
    match found[..] {
        [x, y] if x == other => Some(y),
        [x, y] if y == other => Some(x),
        _ => None,
    }
}

/// How far (in reaches, the side points' larger distance from the old
/// point) a turning corner's row may sit before it counts as runaway: a
/// mitre at a very sharp turn reaches about three widths (the side lines'
/// limit in the polygon), so beyond four the two runs are near parallel
/// and their rows don't really meet.
const TURN_ROW_REACH: f64 = 4.;

/// The profile rows between side points `a` and `b` at the end at `v` of
/// the strip along `v`→`other`.
///
/// Where the strip turns a corner into the strip along `v`→`turn` (a
/// tester's pleated wall, issue #220 follow-up, 2026-12-01), each strip's
/// round is drawn across its own edge (the side points seen along it) and
/// carried along it, and each row sits where the two strips' rows meet:
/// the corner is the mitre of two straight rounded strips, so the rows
/// keep their even spacing through it. A single round between the side
/// points leaned toward one strip and bunched the rows on one side with a
/// kink at the fold.
fn end_rows(
    v: DVec3,
    other: DVec3,
    turn: Option<DVec3>,
    (a, b): (DVec3, DVec3),
    upright: Option<DVec3>,
    shape: &RowShape,
) -> Vec<DVec3> {
    let draw = |corner: DVec3, a: DVec3, b: DVec3| {
        profile(
            corner,
            a,
            b,
            shape.rows,
            shape.depth,
            shape.square,
            shape.shaped,
        )
    };
    let across = |far: DVec3| {
        let axis = (far - v).normalize_or_zero();
        let flat = |q: DVec3| q - axis * (q - v).dot(axis);
        (axis, draw(v, flat(a), flat(b)))
    };
    // EB-CB-01..03 (measured 2026-12-03): where the chain turns onto an
    // edge the surface is flat across (an inset's diagonal), there is no
    // round to mitre with; the rows turn about the old point.
    let flat_run = |far: DVec3| fold_across(v, far, a, b) < FLAT_FOLD;
    let onto_flat = turn.is_some_and(|t| flat_run(other) || flat_run(t));
    if let (None, Some(turn), false) = (upright, turn, onto_flat) {
        let ((d1, r1), (d2, r2)) = (across(other), across(turn));
        let reach = TURN_ROW_REACH * a.distance(v).max(b.distance(v));
        let met: Option<Vec<DVec3>> = r1
            .iter()
            .zip(&r2)
            .map(|(&x, &y)| lines_meet(x, d1, y, d2).filter(|m| m.distance(v) <= reach))
            .collect();
        if let Some(rows) = met {
            return rows;
        }
    }
    let corner = match upright {
        Some(u) => u,
        None if shape.in_cap || (shape.at_point && onto_flat) => v,
        // EBQ-01..05: the old point stays and the middle row ends the
        // Inset along the edge, whatever the side points' levels; the
        // corner patch then meets on the kept point in quads.
        // EBK-19: a round at such a corner turns about that same point.
        None if let Some(d) = shape.corner_slide => v + (other - v).normalize_or_zero() * d,
        None => profile_corner(v, other, a, b, shape.at_point),
    };
    draw(corner, a, b)
}

/// A tester's tapered Y (2026-12-03): where a bevelled edge slants into a
/// flat end polygon (a cap), its round must stay in that cap. True when
/// `v` has exactly one polygon besides the strip's two sides `f1` and `f2`
/// and both side points `a` and `b` lie in its plane.
fn end_in_cap(facts: &Strips, v: u32, (f1, f2): (usize, usize), (a, b): (DVec3, DVec3)) -> bool {
    let mut others = facts.corners[&v]
        .iter()
        .filter(|c| c.face != f1 && c.face != f2);
    let (Some(cap), None) = (others.next(), others.next()) else {
        return false;
    };
    let normal = newell(facts.mesh, cap.face).normalize_or_zero();
    let p = facts.p(v);
    let reach = a.distance(p).max(b.distance(p));
    // Off the plane by less than this share of the width counts as in it.
    const FLAT: f64 = 1e-6;
    normal != DVec3::ZERO
        && [a, b]
            .iter()
            .all(|q| (*q - p).dot(normal).abs() <= FLAT * reach)
}

/// Below this fold (radians) across an edge, the surface counts as flat
/// there.
const FLAT_FOLD: f64 = 1e-3;

/// How far the surface folds across the edge from `v` toward `far`, seen
/// from the side points `a` and `b` (0 where they lie flat across it).
fn fold_across(v: DVec3, far: DVec3, a: DVec3, b: DVec3) -> f64 {
    let axis = (far - v).normalize_or_zero();
    let across = |q: DVec3| {
        let r = q - v;
        (r - axis * r.dot(axis)).normalize_or_zero()
    };
    std::f64::consts::PI - across(a).dot(across(b)).clamp(-1., 1.).acos()
}

/// An unbevelled edge this close to a bevelled edge's line counts as
/// carrying it on (the tester's rounded hole, 2026-11-24).
const IN_LINE_DEGREES: f64 = 15.;

/// Two polygons turning by less than this at their shared edge are one flat
/// surface to Edge Chamfer (`Strips::flat_mitre`).
const FLAT_DEGREES: f64 = 0.1;

/// Where the lines `x + s·d1` and `y + t·d2` meet: the midpoint of their
/// closest points (they meet exactly when they share a plane). `None` when
/// they're parallel.
fn lines_meet(x: DVec3, d1: DVec3, y: DVec3, d2: DVec3) -> Option<DVec3> {
    let r = x - y;
    let (aa, bb, cc) = (d1.dot(d1), d1.dot(d2), d2.dot(d2));
    let (dd, ee) = (d1.dot(r), d2.dot(r));
    let den = aa * cc - bb * bb;
    if den <= PARALLEL_SIN2 * aa * cc {
        return None;
    }
    let s = (bb * ee - cc * dd) / den;
    let t = (aa * ee - bb * dd) / den;
    Some((x + d1 * s + y + d2 * t) / 2.)
}

/// Two strips this close to in line (sin² of the angle between their
/// edges, about 0.06°) carry straight on: their rows are the same.
const PARALLEL_SIN2: f64 = 1e-6;

#[cfg(test)]
mod profile_tests {
    use super::*;

    /// Unequal sides at any corner angle: the rows are the circular arc
    /// stretched to fit, so in the frame of the two sides they lie on the
    /// unit circle about the far corner of the parallelogram, at equal
    /// angles.
    #[test]
    fn unequal_sides_give_the_stretched_arc() {
        for deg in [60f64, 90., 120., 150.] {
            let th = deg.to_radians();
            let (u, w) = (DVec3::X, DVec3::new(th.cos(), th.sin(), 0.));
            let (a, b) = (0.3, 0.1);
            let rows = 6;
            let pts = profile(DVec3::ZERO, u * a, w * b, rows, 100., false, None);
            let alpha = std::f64::consts::FRAC_PI_2 - th / 2.;
            for (k, p) in pts.iter().enumerate() {
                // Coordinates along the two sides.
                let det = u.x * w.y - u.y * w.x;
                let l1 = (p.x * w.y - p.y * w.x) / det / a;
                let l2 = (u.x * p.y - u.y * p.x) / det / b;
                // The same coordinates of the circular arc's point.
                let phi = alpha * (2. * (k + 1) as f64 / rows as f64 - 1.);
                let (sa, ca) = alpha.sin_cos();
                let sum = (1. - phi.cos() * ca) / (sa * sa);
                let diff = phi.sin() / sa;
                assert!((l1 - (sum - diff) / 2.).abs() < 1e-12, "{deg}° row {k}");
                assert!((l2 - (sum + diff) / 2.).abs() < 1e-12, "{deg}° row {k}");
            }
            // At 90° that is an ellipse quarter about (a, b).
            if deg == 90. {
                for p in &pts {
                    let e = ((p.x - a) / a).powi(2) + ((p.y - b) / b).powi(2);
                    assert!((e - 1.).abs() < 1e-12, "{p}");
                }
            }
        }
    }

    #[test]
    fn equal_sides_lean_onto_the_point_between_them() {
        // Side points slid the same distance along two edges that leave the
        // old point at different angles to the selected edge: the corner is
        // the old point, as far from both.
        let v = DVec3::ZERO;
        let a = DVec3::new(0.0866, 0., 0.05).normalize() * 0.1;
        let b = DVec3::new(0., 0.1, 0.);
        let c = profile_corner(v, DVec3::Z, a, b, false);
        assert!(c.length() < 1e-12, "{c}");
        // Level but unequal: no such point, the corner stays level.
        let c = profile_corner(v, DVec3::Z, DVec3::X * 0.3, DVec3::Y * 0.1, false);
        assert!(c.length() < 1e-12, "{c}");
    }
}

/// One polygon corner at a point: the polygon and the points before and
/// after it.
#[derive(Clone, Copy)]
pub(super) struct Corner {
    pub(super) face: usize,
    pub(super) prev: u32,
    pub(super) next: u32,
}

/// A crossing this close to a profile point (as a share of the profile
/// segment) uses that point.
const CROSS_SNAP: f64 = 1e-6;

/// Where the edge from `a` to `b` crosses the polyline `line`: the segment
/// index, the share along that segment and the share `t` along the edge
/// (0 < t ≤ 1). The nearest crossing to `a` when there are several; `None`
/// when the edge misses it (they don't meet in space, or it ends first).
fn crossing(a: DVec3, b: DVec3, line: &[DVec3]) -> Option<(usize, f64, f64)> {
    let d1 = b - a;
    let scale = d1.length().max(1e-12);
    let mut best: Option<(usize, f64, f64)> = None;
    for (seg, w) in line.windows(2).enumerate() {
        let d2 = w[1] - w[0];
        let r = a - w[0];
        let (aa, bb, ee) = (d1.dot(d1), d1.dot(d2), d2.dot(d2));
        let (c, f) = (d1.dot(r), d2.dot(r));
        let denom = aa * ee - bb * bb;
        if denom <= 1e-18 * aa * ee {
            continue; // parallel
        }
        let t = (bb * f - c * ee) / denom;
        let u = (aa * f - bb * c) / denom;
        if t <= CROSS_SNAP || t > 1. + CROSS_SNAP || !(-CROSS_SNAP..=1. + CROSS_SNAP).contains(&u) {
            continue;
        }
        if (a + d1 * t).distance(w[0] + d2 * u) > 1e-7 * scale.max(d2.length()) {
            continue; // skew: they pass without meeting
        }
        if best.is_none_or(|(_, _, bt)| t < bt) {
            best = Some((seg, u.clamp(0., 1.), t.min(1.)));
        }
    }
    best
}

/// Going around a point, the polygons between one selected edge `a` and the
/// next selected edge `b`: `face_a` holds `a`, `face_b` holds `b`, and
/// `between` lists the unselected edges crossed on the way, in order.
struct Gap {
    face_a: usize,
    a: u32,
    between: Vec<u32>,
    face_b: usize,
    b: u32,
}

/// Every [`Gap`] around point `v` from its polygon corners (none across an
/// open border, where the walk can't go round).
fn gaps_around(v: u32, fan: &[Corner], is_sel: &dyn Fn(u32, u32) -> bool) -> Vec<Gap> {
    let mut gaps = Vec::new();
    for start in fan
        .iter()
        .filter(|c| is_sel(v, c.prev) && !is_sel(v, c.next))
    {
        let mut between = vec![start.next];
        let mut at = start.next;
        let mut end = None;
        for _ in 0..fan.len() {
            let Some(c) = fan.iter().find(|c| c.prev == at) else {
                break;
            };
            if is_sel(v, c.next) {
                end = Some((c.face, c.next));
                break;
            }
            between.push(c.next);
            at = c.next;
        }
        if let Some((face_b, b)) = end
            && b != start.prev
        {
            gaps.push(Gap {
                face_a: start.face,
                a: start.prev,
                between,
                face_b,
                b,
            });
        }
    }
    gaps
}

/// Whether `q` lies inside polygon `face` (in its plane, seen along
/// `normal`).
fn within(mesh: &Mesh, face: usize, q: DVec3, normal: DVec3) -> bool {
    let r = &mesh.faces[face].vertices;
    let u = normal.any_orthonormal_vector();
    let w = normal.cross(u);
    let flat = |x: DVec3| (x.dot(u), x.dot(w));
    let (qx, qy) = flat(q);
    let mut inside = false;
    for i in 0..r.len() {
        let (ax, ay) = flat(mesh.vertices[r[i] as usize]);
        let (bx, by) = flat(mesh.vertices[r[(i + 1) % r.len()] as usize]);
        if (ay > qy) != (by > qy) && qx < ax + (qy - ay) / (by - ay) * (bx - ax) {
            inside = !inside;
        }
    }
    inside
}

/// How far along `offset` from point `v` the polygon `face` reaches before
/// one of its edges away from `v` (1 = the whole offset).
fn ray_room(mesh: &Mesh, face: usize, v: u32, offset: DVec3, normal: DVec3) -> f64 {
    let r = &mesh.faces[face].vertices;
    let o = mesh.vertices[v as usize];
    let mut room = f64::INFINITY;
    for i in 0..r.len() {
        let (ia, ib) = (r[i], r[(i + 1) % r.len()]);
        if ia == v || ib == v {
            continue;
        }
        let (a, b) = (mesh.vertices[ia as usize], mesh.vertices[ib as usize]);
        // o + offset t = a + (b - a) s, in the plane.
        let e = b - a;
        let den = offset.cross(e).dot(normal);
        if den.abs() < 1e-15 {
            continue;
        }
        let t = (a - o).cross(e).dot(normal) / den;
        let s = (a - o).cross(offset).dot(normal) / den;
        if t > 0. && (0. ..=1.).contains(&s) {
            room = room.min(t);
        }
    }
    room
}

/// Closes small rounds on a strip's side (see the call). In each polygon,
/// a run of corner points (each between two selected edges) lies on the
/// side lines of the run's edges, each parallel to its edge. Where an edge's
/// two points have passed each other (its side runs backwards), the edge
/// drops out and the side lines on either side meet; repeated until no side
/// runs backwards. Runs where nothing turned back are left exactly as they
/// were.
/// A strip side's outline along a run of edges: `lines` are the edges' side
/// lines (a point, a direction), `raw` the points where consecutive lines
/// meet (`lines.len() - 1` of them). Where an edge's side runs backwards
/// (its two points passed each other), the edge drops out and its
/// neighbours' lines meet instead, until none does. `None` when nothing ran
/// backwards; else the edges left and the points between them.
pub(super) fn close_run(
    lines: &[(DVec3, DVec3)],
    raw: &[DVec3],
    normal: DVec3,
) -> Option<(Vec<usize>, Vec<DVec3>)> {
    let meet = |i: usize, j: usize| -> DVec3 {
        let ((ai, ui), (aj, uj)) = (lines[i], lines[j]);
        let den = ui.cross(uj).dot(normal);
        if den.abs() < 1e-9 {
            return raw[i..j].iter().sum::<DVec3>() / (j - i) as f64;
        }
        ai + ui * ((aj - ai).cross(uj).dot(normal) / den)
    };
    let place =
        |active: &[usize]| -> Vec<DVec3> { active.windows(2).map(|w| meet(w[0], w[1])).collect() };
    let mut active: Vec<usize> = (0..lines.len()).collect();
    let mut changed = false;
    while active.len() > 2 {
        let q = place(&active);
        // The inner edge whose side runs most backwards.
        let worst = (1..active.len() - 1)
            .map(|i| (i, (q[i] - q[i - 1]).dot(lines[active[i]].1)))
            .filter(|&(_, d)| d < 0.)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = worst else {
            break;
        };
        active.remove(i);
        changed = true;
    }
    if !changed {
        return None;
    }
    let q = place(&active);
    Some((active, q))
}

fn collapse_rounds(
    mesh: &Mesh,
    is_sel: &impl Fn(u32, u32) -> bool,
    inside: &BTreeMap<(usize, u32), u32>,
    out: &mut Mesh,
    defs: &mut BTreeMap<u32, Def>,
) -> Vec<(Vec<u32>, DVec3)> {
    let mut closed = Vec::new();
    let p = |v: u32| mesh.vertices[v as usize];
    let faces: BTreeSet<usize> = inside.keys().map(|&(f, _)| f).collect();
    for fi in faces {
        let r = &mesh.faces[fi].vertices;
        let n = r.len();
        let node = |k: usize| inside.get(&(fi, r[k % n])).copied();
        if (0..n).all(|k| node(k).is_some()) {
            continue;
        }
        let normal = newell(mesh, fi);
        for k0 in (0..n).filter(|&k| node(k).is_some() && node(k + n - 1).is_none()) {
            let m = (0..n).take_while(|&j| node(k0 + j).is_some()).count();
            if m < 2 {
                continue;
            }
            let ids: Vec<u32> = (0..m).map(|j| node(k0 + j).unwrap()).collect();
            let raw: Vec<DVec3> = ids.iter().map(|&i| out.vertices[i as usize]).collect();
            // Edge j runs from face corner k0+j-1 to k0+j; node j sits
            // between edges j and j+1. Each edge's side line: its direction
            // through one of its nodes.
            let lines: Vec<(DVec3, DVec3)> = (0..=m)
                .map(|j| {
                    let (a, b) = (r[(k0 + n + j - 1) % n], r[(k0 + j) % n]);
                    let u = (p(b) - p(a)).normalize_or_zero();
                    (raw[j.saturating_sub(1).min(m - 1)], u)
                })
                .collect();
            if (1..m).any(|j| !is_sel(r[(k0 + j - 1) % n], r[(k0 + j) % n])) {
                continue;
            }
            let Some((active, q)) = close_run(&lines, &raw, normal) else {
                continue;
            };
            // Nearly parallel side lines meet far away: leave such a run.
            let reach = (0..m)
                .map(|j| raw[j].distance(p(r[(k0 + j) % n])))
                .fold(0., f64::max);
            let placed: Vec<(u32, DVec3)> = active
                .windows(2)
                .zip(&q)
                .flat_map(|(w, &at)| (w[0]..w[1]).map(move |j| (j, at)))
                .map(|(j, at)| (ids[j], at))
                .collect();
            if placed
                .iter()
                .any(|&(i, at)| at.distance(out.vertices[i as usize]) > 4. * reach)
            {
                continue;
            }
            for w in active.windows(2).zip(&q) {
                let ((a, b), &at) = ((w.0[0], w.0[1]), w.1);
                if b - a > 1 {
                    closed.push(((a..b).map(|j| ids[j]).collect(), at));
                }
            }
            for (id, at) in placed {
                out.vertices[id as usize] = at;
                move_def(defs, id, at, mesh);
            }
        }
    }
    closed
}

/// Says in `defs` that corner point `id` now lies at `at`.
pub(super) fn move_def(defs: &mut BTreeMap<u32, Def>, id: u32, at: DVec3, mesh: &Mesh) {
    let p = |v: u32| mesh.vertices[v as usize];
    if let Some(Def::Inside {
        v, a, b, ta, tb, ..
    }) = defs.get_mut(&id)
        && let Some(shares) = in_frame(p(*a) - p(*v), p(*b) - p(*v), at - p(*v))
    {
        (*ta, *tb) = shares;
    }
}

pub(super) fn newell(mesh: &Mesh, face: usize) -> DVec3 {
    crate::geometry::polygon_maths::cross_sum_indexed(&mesh.vertices, &mesh.faces[face].vertices)
        .normalize_or_zero()
}

pub(crate) fn general(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
    what: &str,
) -> Result<EdgeBevelResult> {
    general_with(mesh, selected, settings, weights, what, None).map(|(result, _)| result)
}

/// Edge Chamfer with where its new points came from, for its Mitering
/// (`edge_chamfer_mitering.rs`).
pub(crate) fn outlined(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
    what: &str,
) -> Result<(EdgeBevelResult, Outline)> {
    general_with(mesh, selected, settings, weights, what, None)
}

/// The points Edge Bevel pushed out of the strips' way.
struct Pushed {
    moved: Mesh,
    moved_points: BTreeSet<u32>,
    /// Points that reached the end of their edge without making room.
    stuck_points: BTreeSet<u32>,
}

// Where point `t` of polygon `fi` (points `r`) slides to get out of
// the way, going `away`: along its edge leading most directly away
// (to a point not in this polygon), or straight across the polygon
// beyond.
fn slide_path(strips: &Strips, fi: usize, r: &[u32], t: u32, away: DVec3) -> Option<DVec3> {
    let (mesh, touched) = (strips.mesh, &strips.touched);
    let p = |v: u32| strips.p(v);
    let far = mesh
        .faces
        .iter()
        .filter_map(|g| {
            let i = g.vertices.iter().position(|&x| x == t)?;
            let m = g.vertices.len();
            Some([g.vertices[(i + 1) % m], g.vertices[(i + m - 1) % m]])
        })
        .flatten()
        .filter(|x| !r.contains(x) && !touched.contains(x))
        .max_by(|&x, &y| {
            let k = |z: u32| (p(z) - p(t)).normalize_or_zero().dot(away);
            k(x).total_cmp(&k(y))
        });
    let along = |x: u32| (p(x) - p(t)).normalize_or_zero().dot(away);
    let from = p(t);
    // The tester's BevelStuck scene (2026-11-25): a corner that sits
    // on a straight line of the surrounding polygons has no edge
    // leading away (its edges run along the line), so it slides
    // straight away across the polygon beyond instead, short of that
    // polygon's far edges.
    match far {
        Some(far) if along(far) >= 0.7 => Some(p(far)),
        _ => {
            let across = mesh.faces.iter().enumerate().find_map(|(gi, g)| {
                if gi == fi || !g.vertices.contains(&t) {
                    return None;
                }
                let gn = newell(mesh, gi);
                let dir = (away - gn * away.dot(gn)).normalize_or_zero();
                let room = ray_room(mesh, gi, t, dir, gn);
                (room.is_finite() && within(mesh, gi, from + dir * (room * 1e-3), gn))
                    .then(|| from + dir * room)
            });
            match (across, far) {
                (Some(q), _) => Some(q),
                (None, Some(far)) if along(far) > 0. => Some(p(far)),
                _ => None,
            }
        }
    }
}

/// The most of the way toward its target a pushed point slides.
const MAX_SLIDE_SHARE: f64 = 0.9;
/// Halvings when searching for the least slide that fits.
const SLIDE_HALVINGS: u32 = 40;

// The least slide toward `to` that fits, found by halving, at most
// 90% of the way; and whether even that didn't fit.
fn least_slide(from: DVec3, to: DVec3, fits: &dyn Fn(DVec3) -> bool) -> (DVec3, bool) {
    let (mut lo, mut hi) = (0., MAX_SLIDE_SHARE);
    if !fits(from.lerp(to, hi)) {
        return (from.lerp(to, hi), true);
    }
    for _ in 0..SLIDE_HALVINGS {
        let m = (lo + hi) * 0.5;
        if fits(from.lerp(to, m)) {
            hi = m;
        } else {
            lo = m;
        }
    }
    (from.lerp(to, hi), false)
}

/// Push the one point off the strips of a polygon whose corner lies between
/// two selected edges, where the strips' sides leave it no room.
fn push_sliver_points(strips: &Strips, pushed: &mut Pushed) {
    let (mesh, width, touched) = (strips.mesh, strips.width, &strips.touched);
    let is_sel = |a: u32, b: u32| strips.is_sel(a, b);
    let p = |v: u32| strips.p(v);
    let weight = |v: u32| strips.weight(v);
    let factor_of = |v: u32, o: u32| strips.factor_of(v, o);
    let path = |fi: usize, r: &[u32], t: u32, away: DVec3| slide_path(strips, fi, r, t, away);
    let slide = least_slide;
    let Pushed {
        moved,
        moved_points,
        stuck_points,
    } = pushed;
    for (fi, f) in mesh.faces.iter().enumerate() {
        let r = &f.vertices;
        let n = r.len();
        let off: Vec<usize> = (0..n).filter(|&k| !touched.contains(&r[k])).collect();
        let [ti] = off[..] else {
            continue;
        };
        let t = r[ti];
        // A corner of this polygon between two selected edges.
        if !(0..n).any(|k| is_sel(r[k], r[(k + n - 1) % n]) && is_sel(r[k], r[(k + 1) % n])) {
            continue;
        }
        let normal = newell(mesh, fi);
        // Where each other corner's side point will roughly be.
        let side_of = |k: usize| -> DVec3 {
            let (x, a, b) = (r[k], r[(k + n - 1) % n], r[(k + 1) % n]);
            let base = |o: u32| width * weight(x) * factor_of(x, o);
            // Inside each selected edge of this polygon at x.
            let into = |o: u32, after: bool| {
                let e = if after { p(o) - p(x) } else { p(x) - p(o) };
                normal.cross(e).normalize_or_zero()
            };
            let (sa, sb) = (is_sel(x, a), is_sel(x, b));
            let d = match (sa, sb) {
                (true, true) => {
                    let (na, nb) = (into(a, false), into(b, true));
                    let cos = na.dot(nb);
                    let w = (base(a) + base(b)) * 0.5;
                    if cos > -1. + 1e-9 {
                        (na + nb) * (w / (1. + cos))
                    } else {
                        DVec3::ZERO
                    }
                }
                (true, false) => into(a, false) * base(a),
                (false, true) => into(b, true) * base(b),
                _ => DVec3::ZERO,
            };
            p(x) + d * 1.1
        };
        let sides: Vec<DVec3> = (1..n).map(|k| side_of((ti + k) % n)).collect();
        // Every consecutive pair turns the polygon's way seen from `at`.
        // ... and keeps a little clear of the sides (half the width), so
        // the polygons around it don't turn to slivers.
        let clear = 0.5 * width * weight(t);
        let fits = |at: DVec3| {
            sides.windows(2).all(|w| {
                let (a, b) = (w[0] - at, w[1] - at);
                let e = w[1] - w[0];
                let k = ((at - w[0]).dot(e) / e.length_squared().max(1e-300)).clamp(0., 1.);
                a.cross(b).dot(normal) > 0.02 * a.length() * b.length()
                    && at.distance(w[0] + e * k) >= clear
            })
        };
        if fits(p(t)) {
            continue;
        }
        // Its edge leading most directly away from the polygon's sides.
        // (From the polygon's own points on the strips, which don't move
        // with the width: the sides may reach past the point.)
        let mid = (1..n).map(|k| p(r[(ti + k) % n])).sum::<DVec3>() / (n - 1) as f64;
        let away = (p(t) - mid).normalize_or_zero();
        let from = p(t);
        let Some(to) = path(fi, r, t, away) else {
            continue;
        };
        let (at, stuck) = slide(from, to, &fits);
        if stuck {
            stuck_points.insert(t);
        }
        // A point shared by two such polygons goes the farther.
        let now = moved.vertices[t as usize];
        if now.distance(from) < at.distance(from) {
            moved.vertices[t as usize] = at;
        }
        moved_points.insert(t);
    }
}

// The tester's BevelStuck scene, wide (2026-11-25): "breaks when we
// reach the vertices that are farther on the same plane". In any
// polygon beside the strips, a point off them that the strip would
// reach (closer to a selected edge of the polygon than the width,
// plus half a width clear) slides away from that edge just as far as
// needed. Only points on a flat stretch of surface: a corner of the
// solid (where the polygons around it turn) stays, as sliding it
// would change the shape.
fn push_flat_points(strips: &Strips, pushed: &mut Pushed) {
    let (mesh, width, touched) = (strips.mesh, strips.width, &strips.touched);
    let is_sel = |a: u32, b: u32| strips.is_sel(a, b);
    let p = |v: u32| strips.p(v);
    let weight = |v: u32| strips.weight(v);
    let factor_of = |v: u32, o: u32| strips.factor_of(v, o);
    let path = |fi: usize, r: &[u32], t: u32, away: DVec3| slide_path(strips, fi, r, t, away);
    let slide = least_slide;
    let Pushed {
        moved,
        moved_points,
        stuck_points,
    } = pushed;
    let seg = |q: DVec3, a: DVec3, b: DVec3| {
        let e = b - a;
        let k = ((q - a).dot(e) / e.length_squared().max(1e-300)).clamp(0., 1.);
        a + e * k
    };
    for (fi, f) in mesh.faces.iter().enumerate() {
        let r = &f.vertices;
        let n = r.len();
        let sel_at = |k: usize| is_sel(r[k % n], r[(k + 1) % n]);
        if !(0..n).any(sel_at) || (0..n).all(sel_at) {
            continue;
        }
        let normal = newell(mesh, fi);
        // Each run of selected edges in this polygon, and the strip's
        // side along it: the outline the bevel will take here (rounds
        // closed), from the run's first point's side to its last's.
        let mut outlines: Vec<(Vec<DVec3>, Vec<DVec3>)> = Vec::new();
        for k0 in (0..n).filter(|&k| sel_at(k) && !sel_at(k + n - 1)) {
            let m = (0..n).take_while(|&j| sel_at(k0 + j)).count();
            let lines: Vec<(DVec3, DVec3)> = (0..m)
                .map(|j| {
                    let (a, b) = (r[(k0 + j) % n], r[(k0 + j + 1) % n]);
                    let u = (p(b) - p(a)).normalize_or_zero();
                    let reach = width * weight(a).max(weight(b)) * factor_of(a, b);
                    (p(a) + normal.cross(u) * reach, u)
                })
                .collect();
            let raw: Vec<DVec3> = lines
                .windows(2)
                .map(|w| {
                    let ((ai, ui), (aj, uj)) = (w[0], w[1]);
                    let den = ui.cross(uj).dot(normal);
                    if den.abs() < 1e-9 {
                        aj
                    } else {
                        ai + ui * ((aj - ai).cross(uj).dot(normal) / den)
                    }
                })
                .collect();
            let inner = match close_run(&lines, &raw, normal) {
                Some((_, q)) => q,
                None => raw,
            };
            let rim: Vec<DVec3> = (0..=m).map(|j| p(r[(k0 + j) % n])).collect();
            let last = lines[m - 1];
            let end = last.0 + last.1 * (p(r[(k0 + m) % n]) - p(r[(k0 + m - 1) % n])).length();
            let side: Vec<DVec3> = std::iter::once(lines[0].0)
                .chain(inner)
                .chain(std::iter::once(end))
                .collect();
            outlines.push((rim, side));
        }
        let u = normal.any_orthonormal_vector();
        let w = normal.cross(u);
        let flat2 = |x: DVec3| (x.dot(u), x.dot(w));
        let off: Vec<u32> = r.iter().copied().filter(|x| !touched.contains(x)).collect();
        for &t in &off {
            let flat = mesh
                .faces
                .iter()
                .enumerate()
                .filter(|(_, g)| g.vertices.contains(&t))
                .all(|(gi, _)| newell(mesh, gi).dot(normal) > 0.9998);
            if !flat {
                continue;
            }
            let clear = 0.5 * width * weight(t);
            // Outside each run's strip (between the run and its side
            // outline) and at least `clear` from the outline.
            let fits = |at: DVec3| {
                outlines.iter().all(|(rim, side)| {
                    let ring: Vec<DVec3> = rim.iter().chain(side.iter().rev()).copied().collect();
                    let (qx, qy) = flat2(at);
                    let mut inside = false;
                    for i in 0..ring.len() {
                        let (ax, ay) = flat2(ring[i]);
                        let (bx, by) = flat2(ring[(i + 1) % ring.len()]);
                        if (ay > qy) != (by > qy) && qx < ax + (qy - ay) / (by - ay) * (bx - ax) {
                            inside = !inside;
                        }
                    }
                    !inside
                        && side
                            .windows(2)
                            .all(|s| at.distance(seg(at, s[0], s[1])) >= clear)
                })
            };
            // From where the corner rule left it, if it moved.
            let from = moved.vertices[t as usize];
            if fits(from) {
                continue;
            }
            let near = outlines
                .iter()
                .flat_map(|(rim, _)| rim.windows(2).map(|e| seg(from, e[0], e[1])))
                .min_by(|x, y| x.distance(from).total_cmp(&y.distance(from)))
                .unwrap_or(from);
            let away = from - near;
            let away = (away - normal * away.dot(normal)).normalize_or_zero();
            if away == DVec3::ZERO {
                continue;
            }
            let Some(to) = path(fi, r, t, away) else {
                continue;
            };
            if (to - from).dot(away) <= 0. {
                continue;
            }
            let (at, stuck) = slide(from, to, &fits);
            if stuck {
                stuck_points.insert(t);
            }
            moved.vertices[t as usize] = at;
            moved_points.insert(t);
        }
    }
}

/// What [`push_points_aside`] did, for the bevel's second run.
pub(super) struct PushedPoints {
    /// Points that reached the end of their edge without making room.
    stuck: BTreeSet<u32>,
    /// Points that moved.
    moved: BTreeSet<u32>,
}

/// Edge Bevel: push the points in the strips' way. `None` when nothing
/// had to move; else the moved mesh and what moved.
fn push_points_aside(strips: &Strips) -> Option<(Mesh, PushedPoints)> {
    let mut pushed = Pushed {
        moved: strips.mesh.clone(),
        moved_points: BTreeSet::new(),
        stuck_points: BTreeSet::new(),
    };
    push_sliver_points(strips, &mut pushed);
    push_flat_points(strips, &mut pushed);
    (!pushed.moved_points.is_empty()).then_some((
        pushed.moved,
        PushedPoints {
            stuck: pushed.stuck_points,
            moved: pushed.moved_points,
        },
    ))
}

/// `stuck`: None lets Edge Bevel first push points in
/// its way (see below); then it runs again on the moved mesh, with the
/// points that reached the end of their edge without making enough room.
fn general_with(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    settings: &EdgeBevelSettings,
    weights: Option<&[f64]>,
    what: &str,
    pushed: Option<&PushedPoints>,
) -> Result<(EdgeBevelResult, Outline)> {
    let make_room = pushed.is_none();
    let facts = Strips::new(mesh, selected, settings, weights, what, pushed)?;
    let chamfer = settings.chamfer;
    // The tester's rounded hole (2026-11-24): "if I'm bevelling, it's
    // because I want to move that stuff out of my way". A polygon with one
    // point off the strips (the sliver between a rounded hole corner and the
    // old square corner) must leave room for the strips' sides: seen from
    // that point, the sides must run around it in order. If they don't, the
    // point slides out along its own edge away from the strips, just as far
    // as needed (so it moves smoothly as the width grows), at most 90% of
    // that edge, and the bevel runs on the moved mesh, the edges into it
    // bending to the sides' even points.
    // The tester (2026-11-24): the bevel comes first and the surrounding
    // edges adapt to it from the start. (Edge Bevel's Loop Slide, where the
    // bevel adapted to them instead, was removed on 2026-12-03, Jason.)
    if make_room
        && !chamfer
        && let Some((moved, pushed)) = push_points_aside(&facts)
    {
        return general_with(&moved, selected, settings, weights, what, Some(&pushed));
    }
    let mut build = Build::start(mesh);
    mitre_points(&facts, &mut build, &facts.touched)?;
    slid_points(&facts, &mut build, &facts.touched)?;
    // Inside a small round (the tester's BevelStuck scene, 2026-11-25:
    // rounds about 0.025 across on a hole's rim), a width past the round's
    // radius takes the strip's side past itself: neighbouring corner points
    // pass each other and the polygon crosses itself (it then drew over the
    // hole). As an offset outline does, the edges whose side has turned
    // back vanish and their neighbours' side lines meet instead: the round
    // closes to a point.
    // The closed rounds' points are welded into one at the end.
    let closed = if chamfer {
        Vec::new()
    } else {
        close_rounds(&facts, &mut build)
    };
    sweep_coves(&facts, &mut build)?;
    arch_outlines(&facts, &mut build)?;
    strip_ends(&facts, &mut build)?;
    extra_edge_crossings(&facts, &mut build)?;
    rebuild_polygons(&facts, &mut build);
    strip_faces(&facts, &mut build);
    close_openings(&facts, &mut build)?;
    let mut welds = closed;
    welds.extend(rows_on_point_welds(&facts, &build));
    let outline = outline(&facts, &build);
    let (result, now) = finish(&facts, build, welds)?;
    Ok((result, outline.renumbered(&now)))
}

/// Edge Bevel: closes the small rounds the width has passed. Returns the
/// points that became one, and where.
fn close_rounds(facts: &Strips, build: &mut Build) -> Vec<(Vec<u32>, DVec3)> {
    let mesh = facts.mesh;
    let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
    let Build {
        out,
        defs,
        inside,
        on_edge,
        ..
    } = build;
    let closed = collapse_rounds(mesh, &is_sel, inside, out, defs);
    let points = NewPoints {
        mesh,
        inside,
        on_edge,
    };
    close_folds(points, &is_sel, out, defs, closed)
}

/// The points beside Edge Bevel's strips alone, for `edge_bevel_hold.rs` to
/// try one width after another.
pub(super) struct SidePoints {
    build: Build,
    /// Points of the mesh itself; the ones after them are new.
    source: usize,
}
impl SidePoints {
    pub(super) fn of(mesh: &Mesh) -> Self {
        SidePoints {
            build: Build::start(mesh),
            source: mesh.vertices.len(),
        }
    }
    /// Lays them out around the points `at`, at `facts.width`.
    pub(super) fn lay(&mut self, facts: &Strips, at: &BTreeSet<u32>) -> Result<()> {
        let build = &mut self.build;
        build.out.vertices.truncate(self.source);
        build.defs.clear();
        build.on_edge.clear();
        build.inside.clear();
        build.kept.clear();
        build.beyond.clear();
        build.across.clear();
        mitre_points(facts, build, at)?;
        slid_points(facts, build, at)?;
        close_rounds(facts, build);
        Ok(())
    }
    /// The new points on unselected edges, by (touched point, far point):
    /// how far each got along its edge, 1 being the far end.
    pub(super) fn along_edges(&self, facts: &Strips) -> BTreeMap<(u32, u32), f64> {
        (self.build.on_edge.iter())
            .map(|(&(v, s), id)| {
                let along = facts.p(s) - facts.p(v);
                let t = match self.build.defs.get(id) {
                    Some(&Def::Edge {
                        v: from, s: to, t, ..
                    }) if (from, to) == (v, s) => t,
                    // Off the edge: the share of it the point has passed.
                    _ => (self.at(*id) - facts.p(v)).dot(along) / along.length_squared(),
                };
                ((v, s), t)
            })
            .collect()
    }
    fn at(&self, id: u32) -> DVec3 {
        self.build.out.vertices[id as usize]
    }
    /// Where polygon `face`'s side next to a strip starts or ends at `v`;
    /// `beyond` is the polygon's point on the other side of `v`.
    pub(super) fn side_end(&self, face: usize, v: u32, beyond: u32) -> Option<DVec3> {
        let build = &self.build;
        let id = (build.inside.get(&(face, v))).or_else(|| build.on_edge.get(&(v, beyond)))?;
        Some(self.at(*id))
    }
    /// Whether one of polygon `face`'s corner points has left it.
    pub(super) fn leaves(&self, facts: &Strips, face: usize) -> bool {
        let normal = newell(facts.mesh, face);
        let inside = &self.build.inside;
        (facts.mesh.faces[face].vertices.iter())
            .filter_map(|&v| inside.get(&(face, v)))
            .any(|&id| !within(facts.mesh, face, self.at(id), normal))
    }
    /// Whether polygon `face`'s new outline crosses itself.
    pub(super) fn crosses(&self, facts: &Strips, face: usize) -> bool {
        NewPoints {
            mesh: facts.mesh,
            inside: &self.build.inside,
            on_edge: &self.build.on_edge,
        }
        .crosses(face, &self.build.out)
    }
}

/// Where Edge Chamfer's new points came from; empty for Edge Bevel, which
/// doesn't use it.
fn outline(facts: &Strips, build: &Build) -> Outline {
    let mut outline = Outline::default();
    if !facts.shape.chamfer {
        return outline;
    }
    outline.slid = build.on_edge.iter().map(|(&(v, _), &id)| (id, v)).collect();
    outline.corners = build.inside.iter().map(|(&(_, v), &id)| (id, v)).collect();
    outline.around = Around::of(facts.mesh, facts.selected);
    for &(v, s) in &outline.around.ahead {
        // The far end: the edge's own point, or where a strip there cut it.
        let to = build.on_edge.get(&(s, v)).copied().unwrap_or(s);
        outline.ahead.push(match build.on_edge.get(&(v, s)) {
            // Triangle Fan slid the end along this edge already.
            Some(&slid) => Ahead {
                from: slid,
                to,
                offset: 0.,
            },
            None => Ahead {
                from: v,
                to,
                offset: facts.width * facts.weight(v) * facts.mean_factor(v),
            },
        });
    }
    outline
}

/// Square and Sharp keep the corner sharp: each strip's middle row runs
/// through the old point (EBS-03). Where two or more strips end at a point
/// that is kept (the Mitering Offset's corner, an unselected edge into it),
/// their middle rows land on the point itself, and the polygon closing the
/// opening between them had no area ("Degenerate face", Jason's cylinder
/// with boxes pushed out of its side, 2026-12-14). Those rows and the point
/// are one point: weld them, and the polygons squashed by it go.
/// Edge Chamfer ending inside a flat surface is the same: with an even
/// number of Segments the end's middle row lands on the kept point. The
/// reference leaves both points there, with a polygon of no size
/// (EBC-Q-MIT3).
fn rows_on_point_welds(facts: &Strips, build: &Build) -> Vec<(Vec<u32>, DVec3)> {
    let (square, chamfer) = (facts.shape.square, facts.shape.chamfer);
    if square == chamfer {
        return Vec::new();
    }
    let owners = new_point_owners(build);
    let used: BTreeSet<u32> = build
        .out
        .faces
        .iter()
        .map(|f| &f.vertices)
        .chain(build.new_faces.iter().map(|(v, _)| v))
        .flatten()
        .copied()
        .collect();
    let mut on_point: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (&id, &v) in &owners {
        let (q, at) = (build.out.vertices[id as usize], facts.p(v));
        if is_row(&build.defs, &id) && q.distance(at) <= ON_POINT {
            on_point.entry(v).or_default().push(id);
        }
    }
    on_point
        .into_iter()
        .filter_map(|(v, mut ids)| {
            if used.contains(&v) {
                ids.push(v);
            } else if chamfer {
                return None;
            }
            (ids.len() >= 2).then(|| (ids, facts.p(v)))
        })
        .collect()
}

/// The bevel's shape settings, worked out once.
struct StripShape {
    chamfer: bool,
    /// Edge Chamfer with Edge End Triangle Fan (EBC-B3-07).
    fan_ends: bool,
    /// Each strip keeps its full width at a corner: Edge Chamfer's Parallel,
    /// Edge Bevel's Even Width.
    parallel: bool,
    /// Square or Sharp: one row at the original edge.
    square: bool,
    rows: u32,
    profile_in_ends: bool,
    /// Edge Bevel: a picked profile's points across the strip (PR-21).
    shaped: Option<Vec<DVec2>>,
    /// Edge Chamfer, and Edge Bevel on a flat wall: the same, as
    /// `edge_chamfer_profile::laid` gives them.
    laid: Option<Vec<DVec2>>,
}

/// What a bevel reads about its selected edges, fixed before any point
/// moves.
pub(super) struct Strips<'a> {
    pub(super) mesh: &'a Mesh,
    selected: &'a BTreeSet<(u32, u32)>,
    settings: &'a EdgeBevelSettings,
    weights: Option<&'a [f64]>,
    /// The tool's name, for messages.
    what: &'a str,
    /// Points Edge Bevel pushed that ran out of edge.
    stuck: BTreeSet<u32>,
    /// Points Edge Bevel pushed out of the strips' way.
    moved: BTreeSet<u32>,
    pub(super) width: f64,
    shape: StripShape,
    /// The selected edges' points.
    pub(super) touched: BTreeSet<u32>,
    /// Per selected edge, how far each side moves per unit of width.
    factor: BTreeMap<(u32, u32), f64>,
    /// Per touched point, the sum and count of its edges' factors.
    at_point: BTreeMap<u32, (f64, f64)>,
    /// Directed edge between touched points -> the polygon traversing it.
    pub(super) face_of: BTreeMap<(u32, u32), usize>,
    /// Per touched point, its polygon corners.
    pub(super) corners: BTreeMap<u32, Vec<Corner>>,
}

impl<'a> Strips<'a> {
    pub(super) fn new(
        mesh: &'a Mesh,
        selected: &'a BTreeSet<(u32, u32)>,
        settings: &'a EdgeBevelSettings,
        weights: Option<&'a [f64]>,
        what: &'a str,
        pushed: Option<&PushedPoints>,
    ) -> Result<Self> {
        let stuck = pushed.map(|p| p.stuck.clone()).unwrap_or_default();
        let moved = pushed.map(|p| p.moved.clone()).unwrap_or_default();
        let options = &settings.options;
        // EBC-B3-07: with Edge End Triangle Fan, Edge Chamfer slides an interior
        // end point along the edges beyond (as Edge Bevel does) and fans
        // triangles from it; with Profile it keeps the point.
        let fan_ends = settings.chamfer && options.edge_end == EdgeEnd::TriangleFan;
        let (width, chamfer) = (settings.width, settings.chamfer);
        let parallel = if chamfer {
            options.parallel
        } else {
            options.even_width
        };
        // EBC-P-02 / EBC-B3-08 / EBS-03: Square and Sharp keep one row at the
        // original edge whatever the Level or Segments, Level 0 / Segments 1
        // included (EBC-Q12 v1).
        // PR-21: a picked profile replaces the shape across the strip and
        // sets the rows (Edge Bevel: its own points at Segments 1).
        let (shaped, laid) = if chamfer {
            (None, edge_chamfer_profile::laid(options))
        } else if let Some(laid) = edge_chamfer_profile::on_flat_wall(mesh, selected, options) {
            (None, Some(laid))
        } else {
            let shaped = crate::edge_bevel::strip_profile(&options.profile, settings.rows);
            (shaped, None)
        };
        let square = shaped.is_none() && options.shape != EdgeBevelShape::Round;
        let rows = match shaped.as_ref().or(laid.as_ref()) {
            Some(graph) => graph.len() as u32 - 1,
            None if square => 2,
            None => settings.rows,
        };
        // EBC-P-02: Edge Chamfer's Square closes each end with its own triangle
        // instead of putting the profile into the end polygon.
        let profile_in_ends = !(chamfer && square);
        // Only the selected edges' points are read below, so only their
        // corners are collected (a drag rebuilds this every frame; a whole-mesh
        // map was most of its cost on large meshes).
        let mut at_touched = vec![false; mesh.vertices.len()];
        for &(a, b) in selected {
            for v in [a, b] {
                *at_touched
                    .get_mut(v as usize)
                    .ok_or("Edge selection is out of date")? = true;
            }
        }
        // Directed edge between selected edges' points -> the polygon
        // traversing it.
        let mut face_of: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        let mut corners: BTreeMap<u32, Vec<Corner>> = BTreeMap::new();
        for (fi, f) in mesh.faces.iter().enumerate() {
            let n = f.vertices.len();
            if !f.vertices.iter().any(|&v| at_touched[v as usize]) {
                continue;
            }
            if mesh.is_polyline(fi) {
                return Err(format!("{what} doesn't work next to polylines yet"));
            }
            for i in (0..n).filter(|&i| at_touched[f.vertices[i] as usize]) {
                let (p, v, q) = (
                    f.vertices[(i + n - 1) % n],
                    f.vertices[i],
                    f.vertices[(i + 1) % n],
                );
                if at_touched[q as usize] {
                    face_of.insert((v, q), fi);
                }
                corners.entry(v).or_default().push(Corner {
                    face: fi,
                    prev: p,
                    next: q,
                });
            }
        }
        for &(a, b) in selected {
            if !face_of.contains_key(&(a, b)) || !face_of.contains_key(&(b, a)) {
                return Err(format!("{what} supports edges between two polygons"));
            }
        }
        let touched: BTreeSet<u32> = selected.iter().flat_map(|&(a, b)| [a, b]).collect();
        let p = |v: u32| mesh.vertices[v as usize];
        // EBC-B3-01: in Width mode the distance each side moves follows the
        // angle θ between the edge's two polygons: 2·Width·sin(θ/2) for Edge
        // Bevel (fits 60/90/120/135°), Width·sin(θ/2) for Edge Chamfer (fits
        // the 90° and 135° samples; the capped 60° sample is open, EBC-Q02).
        let mut factor: BTreeMap<(u32, u32), f64> = BTreeMap::new();
        for &(x, y) in selected {
            let f = if options.mode == EdgeBevelMode::Width {
                let axis = (p(y) - p(x)).normalize_or_zero();
                // Into each polygon, across the edge.
                let in1 = newell(mesh, face_of[&(x, y)]).cross(axis);
                let in2 = newell(mesh, face_of[&(y, x)]).cross(-axis);
                let half = in1.angle_between(in2) / 2.;
                if chamfer { half.sin() } else { 2. * half.sin() }
            } else {
                1.
            };
            factor.insert((x, y), f);
        }
        let mut at_point: BTreeMap<u32, (f64, f64)> = BTreeMap::new();
        for (&(a, b), &f) in &factor {
            for v in [a, b] {
                let e = at_point.entry(v).or_default();
                *e = (e.0 + f, e.1 + 1.);
            }
        }
        Ok(Strips {
            mesh,
            selected,
            settings,
            weights,
            what,
            stuck,
            moved,
            width,
            shape: StripShape {
                chamfer,
                fan_ends,
                parallel,
                square,
                rows,
                profile_in_ends,
                shaped,
                laid,
            },
            touched,
            factor,
            at_point,
            face_of,
            corners,
        })
    }
    pub(super) fn is_sel(&self, a: u32, b: u32) -> bool {
        self.selected.contains(&edge_key(a, b))
    }
    pub(super) fn p(&self, v: u32) -> DVec3 {
        self.mesh.vertices[v as usize]
    }
    fn weight(&self, v: u32) -> f64 {
        self.weights.map_or(1., |w| w[v as usize])
    }
    fn factor_of(&self, v: u32, o: u32) -> f64 {
        self.factor[&edge_key(v, o)]
    }
    fn mean_factor(&self, v: u32) -> f64 {
        self.at_point.get(&v).map_or(1., |&(sum, n)| sum / n)
    }
    /// Edge Chamfer, and Edge Bevel on a flat wall: the rows of a picked profile between the side points
    /// `a` (on the polygon that runs along the edge from its lower point)
    /// and `b` at the strip's end at `v`.
    fn profile_rows(
        &self,
        laid: &[DVec2],
        (v, other): (u32, u32),
        (a, b): (DVec3, DVec3),
        starts_on_b: bool,
    ) -> Vec<DVec3> {
        let end = |far: u32| edge_chamfer_profile::End {
            along: self.p(far) - self.p(v),
            out: newell(self.mesh, self.face_of[&(v, far)])
                + newell(self.mesh, self.face_of[&(far, v)]),
        };
        let next = turn_partner(&self.corners[&v], other, |s| self.is_sel(v, s)).map(end);
        let sides = if starts_on_b { (b, a) } else { (a, b) };
        let depth = self.settings.depth;
        let mut rows = edge_chamfer_profile::rows(laid, sides, &end(other), next.as_ref(), depth);
        if starts_on_b {
            rows.reverse();
        }
        rows
    }
    /// The strips whose profile starts on their second side.
    fn profile_starts(&self) -> BTreeSet<(u32, u32)> {
        if self.shape.laid.is_none() {
            return BTreeSet::new();
        }
        edge_chamfer_profile::starts_on_second(
            self.selected,
            |v, other| turn_partner(&self.corners[&v], other, |s| self.is_sel(v, s)),
            |a, b| self.face_of[&(a, b)],
        )
    }
    /// How many selected edges meet at `v`. Asked at every strip's ends, so
    /// it reads the count made once in [`Strips::new`].
    fn strips_at(&self, v: u32) -> usize {
        self.at_point
            .get(&v)
            .map_or(0, |&(_, count)| count as usize)
    }
    /// The selected edge sharing a polygon corner with unselected (v, s).
    fn partner(&self, v: u32, s: u32) -> Option<u32> {
        self.partners(v, s).next()
    }
    /// The far point of the selected edge beside (v, s) in each polygon on
    /// (v, s) that has one.
    fn partners(&self, v: u32, s: u32) -> impl Iterator<Item = u32> + '_ {
        let is_sel = |a: u32, b: u32| self.is_sel(a, b);
        self.corners[&v].iter().filter_map(move |c| {
            if c.prev == s && is_sel(v, c.next) {
                Some(c.next)
            } else if c.next == s && is_sel(v, c.prev) {
                Some(c.prev)
            } else {
                None
            }
        })
    }
    /// A side point that reaches the far end of its edge stops there (Stop
    /// At Edge) or carries on along the line (provisional EBC-Q10). A stopped
    /// point only makes sense when Auto Weld merges it with the point it
    /// stopped on; otherwise the polygons fold, so it's refused (Jason's QA,
    /// 2026-11-03).
    fn past_end(&self) -> String {
        let what = self.what;
        format!("{what} width reaches the far end of an edge; reduce it or tick Auto Weld")
    }
    /// Whether end point `v` may slide along unselected edge (v, s): the
    /// polygons the slide runs over must face nearly the same way as the
    /// strip's polygons at `v`. Provisional threshold (EBC-Q11, N05): within
    /// 45° counts as one surface, so curved organic meshes bevel; the
    /// reported refusal is a 90° box edge. (It used to need every polygon
    /// around `v` within 20° of each other, which refused ends on ordinary
    /// curved surfaces, Jason 2026-11-15.)
    fn slide_ok(&self, v: u32, s: u32) -> bool {
        let facts = self;
        let mesh = facts.mesh;
        let corners = &facts.corners;
        let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
        let normal = |c: &&Corner| newell(mesh, c.face);
        let strip: Vec<DVec3> = corners[&v]
            .iter()
            .filter(|c| is_sel(v, c.prev) || is_sel(v, c.next))
            .map(|c| normal(&c))
            .collect();
        let limit = 45f64.to_radians().cos();
        corners[&v]
            .iter()
            .filter(|c| c.prev == s || c.next == s)
            .map(|c| normal(&c))
            .all(|n| strip.iter().all(|m| n.dot(*m) > limit))
    }
    /// N08 (Jason, 2026-11-16): an open strip's end point that can't slide
    /// (a slide edge leads over a sharp fold) is kept instead of refusing:
    /// the strip's two new edges close back onto it, as Edge Chamfer's kept
    /// point does (EBC-B3-06). Decided for the whole point, so its two sides
    /// agree.
    fn keep_end(&self, v: u32) -> bool {
        let facts = self;
        let corners = &facts.corners;
        let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
        let partner = |v: u32, s: u32| facts.partner(v, s);
        let slide_ok = |v: u32, s: u32| facts.slide_ok(v, s);
        corners[&v].iter().any(|c| {
            [c.next, c.prev]
                .into_iter()
                .any(|s| !is_sel(v, s) && partner(v, s).is_none() && !slide_ok(v, s))
        })
    }
    /// The polygon corners at a strip's single end `v` that don't lie along
    /// the strip: the cap.
    fn cap_corners(&self, v: u32) -> Vec<Corner> {
        self.corners[&v]
            .iter()
            .filter(|c| !self.is_sel(v, c.prev) && !self.is_sel(v, c.next))
            .copied()
            .collect()
    }
    /// Edge Bevel: where unselected (v, s) runs between two
    /// selected edges, the point where the strips' two sides meet, each side
    /// its strip's width from its edge in its own polygon (the midpoint of
    /// the sides' closest approach when the polygons aren't flat together).
    /// `None` when (v, s) doesn't run between two selected edges, or the
    /// sides are parallel or meet far away; the point then slides as usual.
    fn even_point(&self, v: u32, s: u32) -> Option<(DVec3, Def)> {
        let facts = self;
        let mesh = facts.mesh;
        let width = facts.width;
        let corners = &facts.corners;
        let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
        let p = |v: u32| facts.p(v);
        let weight = |v: u32| facts.weight(v);
        let factor_of = |v: u32, o: u32| facts.factor_of(v, o);
        // (Polygon, selected edge's far point, whether it comes after v.)
        let sides: Vec<(usize, u32, bool)> = corners[&v]
            .iter()
            .filter_map(|c| {
                if c.prev == s && is_sel(v, c.next) {
                    Some((c.face, c.next, true))
                } else if c.next == s && is_sel(v, c.prev) {
                    Some((c.face, c.prev, false))
                } else {
                    None
                }
            })
            .collect();
        let [(f1, o1, n1), (f2, o2, n2)] = sides[..] else {
            return None;
        };
        if o1 == o2 {
            return None;
        }
        // Each side runs inside its polygon (left of the edge as the polygon
        // runs). Facing (v, s) went wrong when (v, s) lies in line with a
        // selected edge (the tester's rounded hole: the old corner's edge
        // continues the rim), and the side flipped into the hole.
        let side = |face: usize, o: u32, after: bool| -> Option<(DVec3, DVec3, f64)> {
            let u = (p(o) - p(v)).try_normalize()?;
            let w = newell(mesh, face).cross(u).try_normalize()?;
            let w = if after { w } else { -w };
            let d = width * weight(v) * factor_of(v, o);
            Some((p(v) + w * d, u, d))
        };
        let ((a1, u1, d1), (a2, u2, d2)) = (side(f1, o1, n1)?, side(f2, o2, n2)?);
        let b = u1.dot(u2);
        let denom = 1. - b * b;
        if denom < 1e-9 {
            return None;
        }
        let r = a1 - a2;
        let (c, f) = (u1.dot(r), u2.dot(r));
        let (t1, t2) = ((b * f - c) / denom, (f - b * c) / denom);
        let q = (a1 + u1 * t1 + a2 + u2 * t2) / 2.;
        if q.distance(p(v)) > 20. * d1.max(d2) {
            return None;
        }
        // The bevel comes first: geometry in the way was pushed aside
        // before this (`push_points_aside`), so the point keeps its even
        // width.
        let x = q - p(v);
        // The point in a polygon's frame (for UVs): v + ta·(o − v) + tb·(s − v),
        // in f1's, or f2's where (v, s) runs in line with f1's edge (the
        // tester's rounded hole), else along that edge alone.
        let frame = |face: usize, a: u32| {
            let (ta, tb) = in_frame(p(a) - p(v), p(s) - p(v), x)?;
            Some(Seen { face, a, ta, tb })
        };
        let along = |face: usize, a: u32| {
            let ea = p(a) - p(v);
            let ta = x.dot(ea) / ea.length_squared().max(1e-300);
            Seen {
                face,
                a,
                ta,
                tb: 0.,
            }
        };
        let (home, across) = match (frame(f1, o1), frame(f2, o2)) {
            (Some(one), two) => (one, two.unwrap_or_else(|| along(f2, o2))),
            (None, Some(two)) => (two, along(f1, o1)),
            (None, None) => (along(f1, o1), along(f2, o2)),
        };
        let Seen { face, a, ta, tb } = home;
        let def = Def::Inside {
            face,
            v,
            a,
            b: s,
            ta,
            tb,
            across: Some(across),
        };
        Some((q, def))
    }
    /// How the point `x` away from `v` is made where unselected (v, s) splits
    /// a flat surface between two selected edges. `None` without those two.
    fn off_split(&self, v: u32, s: u32, x: DVec3) -> Option<Def> {
        let from = |o: u32| self.p(o) - self.p(v);
        let seen: Vec<Seen> = self.corners[&v]
            .iter()
            .filter_map(|c| {
                let a = match (c.prev == s, c.next == s) {
                    (true, _) => c.next,
                    (_, true) => c.prev,
                    _ => return None,
                };
                let edge = from(a);
                // Where the split runs in line with the selected edge the
                // polygon has no frame: along that edge alone.
                let (ta, tb) = in_frame(edge, from(s), x)
                    .unwrap_or_else(|| (x.dot(edge) / edge.length_squared().max(1e-300), 0.));
                let face = c.face;
                self.is_sel(v, a).then_some(Seen { face, a, ta, tb })
            })
            .collect();
        let [one, two] = seen[..] else {
            return None;
        };
        let holds = |x: Seen| x.ta >= 0. && x.tb >= 0.;
        let seen = if holds(two) && !holds(one) {
            [two, one]
        } else {
            [one, two]
        };
        Some(Def::OffSplit { v, s, seen })
    }
    /// Whether unselected (v, s) only splits a flat surface in two.
    fn splits_flat(&self, v: u32, s: u32) -> bool {
        let beside: Vec<DVec3> = self.corners[&v]
            .iter()
            .filter(|c| c.prev == s || c.next == s)
            .map(|c| newell(self.mesh, c.face).normalize_or_zero())
            .collect();
        matches!(beside[..], [n1, n2] if n1.dot(n2) >= FLAT_DEGREES.to_radians().cos())
    }
    /// The corner at `v` that unselected (v, s) splits between two selected
    /// edges, as one polygon would have it.
    fn split_corner(&self, v: u32, s: u32) -> Option<Cove> {
        let fan = &self.corners[&v];
        let before = fan.iter().find(|c| c.next == s && self.is_sel(v, c.prev))?;
        let after = fan.iter().find(|c| c.prev == s && self.is_sel(v, c.next))?;
        (before.prev != after.next).then_some(Cove {
            v,
            a: before.prev,
            b: after.next,
            faces: (before.face, after.face),
            split: Some(s),
        })
    }
    /// How far edge (x, y), a key, folds: the sine of the angle between its
    /// two sides, above 0 bending outward.
    fn bend(&self, (x, y): (u32, u32)) -> f64 {
        let side = |edge| newell(self.mesh, self.face_of[&edge]);
        let along = (self.p(y) - self.p(x)).normalize_or_zero();
        side((x, y)).cross(side((y, x))).dot(along)
    }
    /// The selected edges at `v`, from the polygons around it alone.
    fn strip_edges(&self, v: u32) -> BTreeSet<(u32, u32)> {
        self.corners[&v]
            .iter()
            .flat_map(|c| [c.prev, c.next])
            .filter(|&o| self.is_sel(v, o))
            .map(|o| edge_key(v, o))
            .collect()
    }
    /// EBK-15 (measured 2026-12-29): where three or more Round strips meet,
    /// all bending outward, an unselected edge that splits a flat side
    /// changes nothing.
    fn split_changes_nothing(&self, v: u32) -> bool {
        let shape = &self.shape;
        let strips = self.strip_edges(v);
        !shape.square
            && shape.shaped.is_none()
            && matches!(
                self.settings.options.corner,
                CornerPattern::Balanced | CornerPattern::Patch
            )
            && strips.len() >= CORNER_STRIPS
            && strips.iter().all(|&edge| self.bend(edge) > LEAST_BEND)
    }
    /// Edge Bevel: the corner point a whole flat side would have, where
    /// unselected (v, s) splits it between two selected edges and should
    /// make no difference; the edge bends to it. `None` where the point
    /// slides along the edge (EB-CB-02, EBF-02), and where the edge is too
    /// short.
    ///
    /// It makes none by the measurement ([`Self::split_changes_nothing`]),
    /// and where the slid point would land on the wrong side of a strip,
    /// folding it over itself. The reference does fold there (EBF-03); the
    /// whole side's corner instead is a deliberate difference (the
    /// maintainer, 2026-12-29).
    fn unsplit_corner(&self, v: u32, s: u32) -> Option<(DVec3, Def)> {
        if self.shape.chamfer || !self.splits_flat(v, s) {
            return None;
        }
        let Cove { a, b, faces, .. } = self.split_corner(v, s)?;
        let normal = (newell(self.mesh, faces.0) + newell(self.mesh, faces.1)).normalize();
        let toward = |o: u32| (self.p(o) - self.p(v)).normalize_or_zero();
        let (ua, ub, us) = (toward(a), toward(b), toward(s));
        let folds = [ua.cross(normal), normal.cross(ub)]
            .iter()
            .any(|into| us.dot(*into) < -LEAST_FOLD);
        if !folds && !self.split_changes_nothing(v) {
            return None;
        }
        let base = self.width * self.weight(v) * (self.factor_of(v, a) + self.factor_of(v, b)) / 2.;
        let x = if self.shape.parallel {
            sides_cross((ua.cross(normal), normal.cross(ub)), base)
        } else {
            bisector_offset((ua, ub), normal, base)
        };
        let along = self.p(s) - self.p(v);
        if x.dot(along) >= along.length_squared() {
            return None;
        }
        Some((self.p(v) + x, self.off_split(v, s, x)?))
    }
    /// Edge Chamfer: where unselected (v, s) only splits a flat surface
    /// between two selected edges, the point where the strips' two sides
    /// cross, as in one unsplit polygon (`inside_corner_point`). Kept on
    /// (v, s) it was the Offset from one edge only, and the corner's rows
    /// folded over (issue #2227). `None` where the surface bends at (v, s).
    fn flat_mitre(&self, v: u32, s: u32) -> Option<(DVec3, Def)> {
        if !self.splits_flat(v, s) {
            return None;
        }
        let (q, _) = self.even_point(v, s)?;
        Some((q, self.off_split(v, s, q - self.p(v))?))
    }
    /// EBC-B3-06: a point on an open border keeps its border open.
    fn on_border(&self, v: u32) -> bool {
        let corners = &self.corners;
        let mut count: BTreeMap<u32, u32> = BTreeMap::new();
        for c in &corners[&v] {
            *count.entry(c.prev).or_default() += 1;
            *count.entry(c.next).or_default() += 1;
        }
        count.values().any(|&n| n == 1)
    }
}

/// What a bevel has built so far.
struct Build {
    out: Mesh,
    /// How each new point was made.
    defs: BTreeMap<u32, Def>,
    /// Points on unselected edges, by (touched point, far point).
    on_edge: BTreeMap<(u32, u32), u32>,
    /// Points at corners between two selected edges, by (polygon, point).
    inside: BTreeMap<(usize, u32), u32>,
    /// Touched points Edge Chamfer keeps, on edges away from the strips.
    kept: BTreeSet<u32>,
    /// Points slid along edges away from the strips (fan apexes).
    beyond: BTreeSet<u32>,
    /// An Edge Chamfer point stopped at the end of its room: it merges with
    /// the point there, whatever Auto Weld says (CSE-06).
    stopped: bool,
    /// Edge Bevel ends whose extra edges (no strip side) can't slide: where
    /// the end's profile crosses them, they end on it and the point goes
    /// (tester's report, 2026-11-24); see `crossing`.
    across: BTreeMap<u32, Vec<u32>>,
    /// Corners opened around a cove (issue #220), by (polygon, point): the
    /// ends of the polygon's part of the round, one point twice where a
    /// splitting edge leaves it only that.
    swept: BTreeMap<(usize, u32), (u32, u32)>,
    /// Profile rows between two points, shared by pair.
    row_cache: BTreeMap<(u32, u32), Vec<u32>>,
    /// Strip ends: per (edge, end point), the F1-side point, the profile
    /// rows and the F2-side point.
    ends: BTreeMap<(u32, u32, u32), Vec<u32>>,
    /// Points that end a rounded corner outline (Corner Pattern None).
    arch_ends: BTreeSet<u32>,
    /// End profiles extended by the extra edges crossing them.
    ext_runs: Vec<Vec<u32>>,
    /// Per rebuilt polygon, the source corner each new corner came from.
    from_corner: BTreeMap<usize, Vec<usize>>,
    /// New polygons with their homes (the source polygons they lie on).
    new_faces: Vec<(Vec<u32>, Vec<usize>)>,
    strip_edges: BTreeSet<(u32, u32)>,
    through_corner: BTreeSet<(u32, u32)>,
    /// Per strip polygon (the first new polygons): its edge and two sides.
    strips: Vec<(u32, u32, usize, usize)>,
    /// Per new polygon after the strips: what it closes.
    pieces: Vec<Piece>,
}

/// A new polygon that closes the opening around touched point `at`.
#[derive(Clone)]
struct Piece {
    at: u32,
    /// The source polygons it lies nearest to, several where it is as near
    /// to each. Empty outside a corner patch.
    near: Vec<usize>,
}

impl Build {
    fn start(mesh: &Mesh) -> Self {
        Build {
            out: mesh.clone(),
            defs: BTreeMap::new(),
            on_edge: BTreeMap::new(),
            inside: BTreeMap::new(),
            kept: BTreeSet::new(),
            beyond: BTreeSet::new(),
            stopped: false,
            across: BTreeMap::new(),
            swept: BTreeMap::new(),
            row_cache: BTreeMap::new(),
            ends: BTreeMap::new(),
            arch_ends: BTreeSet::new(),
            ext_runs: Vec::new(),
            from_corner: BTreeMap::new(),
            new_faces: Vec::new(),
            strip_edges: BTreeSet::new(),
            through_corner: BTreeSet::new(),
            strips: Vec::new(),
            pieces: Vec::new(),
        }
    }
}

/// Add a point to the mesh being built.
fn push_point(out: &mut Mesh, q: DVec3) -> Result<u32> {
    let i = u32::try_from(out.vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
    out.vertices.push(q);
    Ok(i)
}

/// Mitred meeting points (Edge Bevel; the tester's L-shape, 2026-11-24).
/// Going around a point, where two or more unselected edges lie between
/// two selected edges (a corner whose surrounding polygons are split),
/// the two strips' sides meet at one point: each side its strip's width
/// from its edge in its own outer polygon, where they cross. Every edge
/// between them ends there, as a real bevel's corner does.
/// Before, each such edge took its own slid point, so the two strips
/// never met and their corner was left as a hole closed by one polygon.
/// Corner Pattern None keeps the two slid points instead and rounds the
/// outline between them (below).
fn mitre_points(facts: &Strips, build: &mut Build, touched: &BTreeSet<u32>) -> Result<()> {
    let width = facts.width;
    let depth = facts.settings.depth;
    let options = &facts.settings.options;
    let corners = &facts.corners;
    let chamfer = facts.shape.chamfer;
    let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
    let p = |v: u32| facts.p(v);
    let weight = |v: u32| facts.weight(v);
    let factor_of = |v: u32, o: u32| facts.factor_of(v, o);
    let strips_at = |v: u32| facts.strips_at(v);
    let push = push_point;
    let Build {
        ref mut out,
        ref mut defs,
        ref mut on_edge,
        ..
    } = *build;
    if !chamfer && !options.corner.rounds_outline() {
        for &v in touched {
            if strips_at(v) < 2 {
                continue;
            }
            for gap in gaps_around(v, &corners[&v], &is_sel) {
                let Gap {
                    face_a,
                    a,
                    between,
                    face_b,
                    b,
                } = gap;
                if between.len() < 2 {
                    continue;
                }
                // Where each strip's side would slide along the outer split
                // line, and the middle of the rounded outline between those
                // two points around the old point: the corner's top point.
                // (Corner Pattern None keeps that whole rounded outline; the
                // other patterns close it to this one point. The two sides'
                // crossing lay far behind the corner and pinched the corner
                // into a thin wedge; the tester's Maya pictures put the top
                // point just inside the old corner.)
                // The tester's enlarged Maya pictures (2026-11-24): the band
                // on top keeps its full width into the corner, and the split
                // lines end where the two strips' sides cross. Each side is
                // the strip's width from its edge, toward the polygons
                // between (`face_a` / `face_b` hold the strips' other sides).
                let _ = (face_a, face_b, depth);
                let side = |o: u32, s: u32| -> Option<DVec3> {
                    let e = (p(o) - p(v)).try_normalize()?;
                    let t = p(s) - p(v);
                    (t - e * t.dot(e)).try_normalize()
                };
                let (Some(na), Some(nb)) =
                    (side(a, between[0]), side(b, between[between.len() - 1]))
                else {
                    continue;
                };
                let c = na.dot(nb);
                if c.abs() > 0.95 {
                    continue;
                }
                // q·na = wa and q·nb = wb, with q in the plane of na, nb.
                let (wa, wb) = (
                    width * weight(v) * factor_of(v, a),
                    width * weight(v) * factor_of(v, b),
                );
                let (al, be) = ((wa - c * wb) / (1. - c * c), (wb - c * wa) / (1. - c * c));
                let q = p(v) + na * al + nb * be;
                // In the frame of the first polygon between (for UVs).
                let (s1, s2) = (between[0], between[1]);
                let Some(middle) = corners[&v]
                    .iter()
                    .find(|c| (c.prev == s1 && c.next == s2) || (c.prev == s2 && c.next == s1))
                    .map(|c| c.face)
                else {
                    continue;
                };
                let (ea, eb, x) = (p(s1) - p(v), p(s2) - p(v), q - p(v));
                let (aa, ab, b2) = (ea.dot(ea), ea.dot(eb), eb.dot(eb));
                let det = aa * b2 - ab * ab;
                if det.abs() < 1e-18 {
                    continue;
                }
                let id = push(out, q)?;
                defs.insert(
                    id,
                    Def::Inside {
                        face: middle,
                        v,
                        a: s1,
                        b: s2,
                        ta: (x.dot(ea) * b2 - x.dot(eb) * ab) / det,
                        tb: (x.dot(eb) * aa - x.dot(ea) * ab) / det,
                        across: None,
                    },
                );
                for &s in &between {
                    on_edge.insert((v, s), id);
                }
            }
        }
    }
    Ok(())
}

/// How far Edge Chamfer's point at `v` may slide along unselected edge
/// (v, s) of length `len` before it stops and becomes one with the point it
/// meets there. `None`: no stop of its own.
///
/// * Stop At Edge on: half the edge when a point slides toward it from the
///   other end, the whole edge when not (CSE-03, CSE-10).
/// * Off, Mode Inset: points sliding toward each other cross; one that
///   slides alone still stops at the far end (CSE-09).
fn chamfer_room(facts: &Strips, v: u32, s: u32, len: f64) -> Option<f64> {
    let options = &facts.settings.options;
    if !facts.shape.chamfer || facts.partner(v, s).is_none() {
        return None;
    }
    let far_touched = facts.touched.contains(&s);
    if far_touched && facts.partner(s, v).is_some() {
        return options.stop_at_edge.then_some(len / 2.);
    }
    // A fanned end leaves its place, so there is no point to stop on.
    let far_point_stays = !far_touched || !facts.shape.fan_ends;
    let stops = options.stop_at_edge || options.mode == EdgeBevelMode::Inset;
    (stops && far_point_stays).then_some(len)
}

/// The point on unselected edge (v, s): slid along it, at the even point
/// between two strips, or left to the end profile or kept.
fn slide_edge_point(facts: &Strips, build: &mut Build, v: u32, s: u32) -> Result<()> {
    let width = facts.width;
    let options = &facts.settings.options;
    let touched = &facts.touched;
    let chamfer = facts.shape.chamfer;
    let parallel = facts.shape.parallel;
    let fan_ends = facts.shape.fan_ends;
    let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
    let p = |v: u32| facts.p(v);
    let weight = |v: u32| facts.weight(v);
    let factor_of = |v: u32, o: u32| facts.factor_of(v, o);
    let mean_factor = |v: u32| facts.mean_factor(v);
    let partner = |v: u32, s: u32| facts.partner(v, s);
    let keep_end = |v: u32| facts.keep_end(v);
    let even_point = |v: u32, s: u32| facts.even_point(v, s);
    let strips_at = |v: u32| facts.strips_at(v);
    let past_end = || facts.past_end();
    let push = push_point;
    let Build {
        ref mut out,
        ref mut defs,
        ref mut on_edge,
        ref mut kept,
        ref mut stopped,
        ref mut beyond,
        ref mut across,
        ..
    } = *build;
    if is_sel(v, s) || on_edge.contains_key(&(v, s)) {
        return Ok(());
    }
    let along = p(s) - p(v);
    let len = along.length();
    let dir = along / len;
    // Where two strips meet, the rules for edges in line, pushed or short
    // come first (`even_point`: the tester's rounded hole).
    let corner_first = facts.strip_edges(v).len() >= CORNER_STRIPS;
    let unsplit = || facts.unsplit_corner(v, s);
    if let Some((q, def)) = corner_first.then(unsplit).flatten() {
        let id = push(out, q)?;
        defs.insert(id, def);
        on_edge.insert((v, s), id);
        return Ok(());
    }
    // EB-CB-02 (measured 2026-12-03): an unbevelled edge between
    // two bevelled ones keeps its line, its point sliding the
    // Inset along it like any side point. Only an edge running
    // within 15° of its strip's edge (the tester's rounded hole:
    // the rim's edge carries on to the old corner) gives the
    // strip no width to slide along, and an edge whose far point
    // was pushed out of the way bends to the bevel (the tester,
    // 2026-11-24: "the bevel comes first"); those take the point
    // where the two strips' sides meet. So does an edge too short to
    // slide the Inset along (provisional, EBC-Q-CB1), so a wide bevel
    // still works where it did before.
    let in_line = || {
        partner(v, s).is_some_and(|o| {
            let axis = (p(o) - p(v)).normalize_or_zero();
            dir.cross(axis).length() < IN_LINE_DEGREES.to_radians().sin()
        })
    };
    let runs_off =
        || partner(v, s).is_some_and(|o| width * weight(v) * factor_of(v, o) >= len - 1e-9);
    if !chamfer
        && (in_line() || facts.moved.contains(&s) || runs_off())
        && let Some((q, def)) = even_point(v, s)
    {
        let id = push(out, q)?;
        defs.insert(id, def);
        on_edge.insert((v, s), id);
        return Ok(());
    }
    if let Some((q, def)) = unsplit() {
        let id = push(out, q)?;
        defs.insert(id, def);
        on_edge.insert((v, s), id);
        return Ok(());
    }
    if parallel
        && let Some((q, def)) = facts.flat_mitre(v, s)
        && (q - p(v)).dot(dir) < len
    {
        let id = push(out, q)?;
        defs.insert(id, def);
        on_edge.insert((v, s), id);
        return Ok(());
    }
    let partner = partner(v, s);
    let distance = match partner {
        // Chamfer keeps the strip parallel to the selected edge
        // in this polygon. Where the polygons on the two sides
        // disagree, the shorter way counts (CSE-02).
        Some(_) if parallel => facts
            .partners(v, s)
            .map(|o| {
                let axis = (p(o) - p(v)).normalize_or_zero();
                width * weight(v) * factor_of(v, o) / dir.cross(axis).length().max(1e-9)
            })
            .fold(f64::INFINITY, f64::min),
        Some(o) => width * weight(v) * factor_of(v, o),
        // A strip's single end whose extra edges lie across its
        // end profile (the cap side): decided once the profile
        // exists.
        None if !fan_ends && keep_end(v) && strips_at(v) == 1 => {
            across.entry(v).or_default().push(s);
            return Ok(());
        }
        // Sliding the end point along an edge away from the
        // strips is only allowed where the polygons it slides
        // over face the strip's way (the measured grid cases,
        // UVN-T-01 / EBC-B3-06; EBC-Q11). At a sharp fold the
        // point stays put instead (N08).
        None if (chamfer && !fan_ends) || keep_end(v) => {
            kept.insert(v);
            return Ok(());
        }
        None => width * weight(v) * mean_factor(v),
    };
    let distance = match chamfer_room(facts, v, s, len) {
        Some(room) if distance >= room - 1e-9 => {
            *stopped = true;
            room
        }
        _ if options.stop_at_edge && distance >= len - 1e-9 => {
            // Edge Bevel's Auto Weld joins it with whatever is there.
            if !options.auto_weld || (chamfer && touched.contains(&s)) {
                return Err(past_end());
            }
            len
        }
        _ => distance,
    };
    let id = push(out, p(v) + dir * distance)?;
    defs.insert(
        id,
        Def::Edge {
            v,
            s,
            t: distance / len,
            flat: Vec::new(),
        },
    );
    on_edge.insert((v, s), id);
    if partner.is_none() {
        beyond.insert(id);
    }
    Ok(())
}

/// `x` as shares of the edges `a` and `b`; `None` where those run in line.
fn in_frame(a: DVec3, b: DVec3, x: DVec3) -> Option<(f64, f64)> {
    let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b));
    let det = aa * bb - ab * ab;
    (det.abs() > 1e-12 * aa * bb).then(|| {
        (
            (x.dot(a) * bb - x.dot(b) * ab) / det,
            (x.dot(b) * aa - x.dot(a) * ab) / det,
        )
    })
}

/// How far Edge Bevel's point inside a polygon corner lies from the old
/// point: `ua` and `ub` run along the corner's two edges, the one before it
/// and the one after it.
///
/// EB-FOLD-03 (measured 2026-12-02; EBC-RND1-01): Edge Bevel's
/// point moves along the corner's bisector, into the polygon,
/// by the width × max(1, 2·sin(t/2)) for the turn t between
/// the two edges (|ua + ub| = 2·|cos(φ/2)| for the polygon's
/// corner angle φ), convex or concave alike. So a square turn
/// keeps the full width from both edges, a gentler one is a
/// little narrower (60°: 87%), and a corner turning less than
/// 60° moves exactly the width.
fn bisector_offset((ua, ub): (DVec3, DVec3), normal: DVec3, base: f64) -> DVec3 {
    let into = (ua.cross(normal) + normal.cross(ub)).normalize_or_zero();
    into * (base * (ua + ub).length().max(1.))
}

/// How far the point inside a polygon corner lies from the old point where
/// the two strips' sides cross, each `base` from its edge: Edge Chamfer's
/// Parallel and Edge Bevel's Even Width. `na` and `nb` point into the polygon,
/// across the corner's two edges.
fn sides_cross((na, nb): (DVec3, DVec3), base: f64) -> DVec3 {
    let cos = na.dot(nb);
    if cos > -1. + 1e-9 {
        (na + nb) * (base / (1. + cos))
    } else {
        DVec3::ZERO
    }
}

/// The point inside polygon corner `c` at `v`, between two selected edges.
fn inside_corner_point(facts: &Strips, build: &mut Build, v: u32, c: &Corner) -> Result<()> {
    let mesh = facts.mesh;
    let width = facts.width;
    let options = &facts.settings.options;
    let corners = &facts.corners;
    let stuck = &facts.stuck;
    let chamfer = facts.shape.chamfer;
    let parallel = facts.shape.parallel;
    let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
    let p = |v: u32| facts.p(v);
    let weight = |v: u32| facts.weight(v);
    let factor_of = |v: u32, o: u32| facts.factor_of(v, o);
    let strips_at = |v: u32| facts.strips_at(v);
    let past_end = || facts.past_end();
    let push = push_point;
    let Build {
        ref mut out,
        ref mut defs,
        ref mut inside,
        ..
    } = *build;
    let (a, b) = (p(c.prev) - p(v), p(c.next) - p(v));
    let (la, lb) = (a.length(), b.length());
    let (ua, ub) = (a / la, b / lb);
    let base = width * weight(v) * (factor_of(v, c.prev) + factor_of(v, c.next)) * 0.5;
    // Each side line is `base` from its edge, toward the
    // polygon's inside (left of the edge as the polygon runs);
    // where the corner bends the other way (wider than 180°
    // inside the polygon, as along a rounded rim seen from the
    // top), the point still goes to the polygon's side.
    let normal = newell(mesh, c.face);
    let (na, nb) = (ua.cross(normal), normal.cross(ub));
    let offset = if parallel {
        sides_cross((na, nb), base)
    } else if chamfer {
        (ua + ub) * base
    } else {
        bisector_offset((ua, ub), normal, base)
    };
    // Where the polygon is too thin for the width (the sliver
    // between a rounded hole corner and the old square corner),
    // the point would land outside it and the polygon would
    // flip. The bevel keeps its width (the polygon's other point
    // was pushed out of the way, and its edges bend to even
    // points), unless that point ran out of edge: then it slides
    // toward the polygon's points off the strips, at most half
    // way.
    let keep = !mesh.faces[c.face]
        .vertices
        .iter()
        .any(|x| stuck.contains(x));
    let offset = if chamfer || keep || within(mesh, c.face, p(v) + offset, normal) {
        offset
    } else {
        let off: Vec<DVec3> = mesh.faces[c.face]
            .vertices
            .iter()
            .filter(|&&x| strips_at(x) == 0)
            .map(|&x| p(x))
            .collect();
        if off.is_empty() {
            offset * 0.5 * ray_room(mesh, c.face, v, offset, normal).min(1.)
        } else {
            let target = off.iter().sum::<DVec3>() / off.len() as f64;
            let to = target - p(v);
            to * (base / to.length().max(1e-12)).min(0.5)
        }
    };
    // The offset along each edge (negative on a corner that
    // bends the other way; zero when the edges are in line).
    let k = ua.dot(ub);
    let (sa, sb) = if 1. - k * k > 1e-9 {
        (
            (offset.dot(ua) - offset.dot(ub) * k) / (1. - k * k),
            (offset.dot(ub) - offset.dot(ua) * k) / (1. - k * k),
        )
    } else {
        (0., 0.)
    };
    // A corner point has no point to stop on. It passes an
    // edge's far end when it lies beyond it both along that edge
    // and in the edges' own frame: on a wide corner sa and sb
    // are much longer than the distance along the edge (the
    // tester's BevelStuck scene, 2026-11-25, refused a 158°
    // corner at a third of the edge's length), on a sharp one
    // shorter.
    // Where the edge's far end is such a corner point too, in
    // the same polygon, the two close together instead (see
    // `collapse_rounds`). Edge Chamfer is the other way round: its corner
    // points don't stop it (CSE-07), but one that passes such a corner
    // point is still refused (a closed loop round one polygon, EBC-Q-CSE1).
    let corner_too = |o: u32| {
        corners[&o]
            .iter()
            .any(|d| d.face == c.face && is_sel(o, d.prev) && is_sel(o, d.next))
    };
    let past = |s: f64, u: DVec3, l: f64, o: u32| {
        s.min(offset.dot(u)) >= l - 1e-9 && chamfer == corner_too(o)
    };
    // Edge Bevel's Auto Weld holds the width where this point arrives and
    // joins it with the one there (`edge_bevel_hold.rs`).
    let joins = !chamfer && options.auto_weld;
    if options.stop_at_edge && !joins && (past(sa, ua, la, c.prev) || past(sb, ub, lb, c.next)) {
        return Err(past_end());
    }
    let id = push(out, p(v) + offset)?;
    defs.insert(
        id,
        Def::Inside {
            face: c.face,
            v,
            a: c.prev,
            b: c.next,
            ta: sa / la,
            tb: sb / lb,
            across: None,
        },
    );
    inside.insert((c.face, v), id);
    Ok(())
}

/// The new points around the touched points `at`: on their unselected edges
/// and inside their corners between two selected edges.
fn slid_points(facts: &Strips, build: &mut Build, at: &BTreeSet<u32>) -> Result<()> {
    for &v in at {
        for c in &facts.corners[&v] {
            for s in [c.next, c.prev] {
                slide_edge_point(facts, build, v, s)?;
            }
            if facts.is_sel(v, c.prev) && facts.is_sel(v, c.next) {
                inside_corner_point(facts, build, v, c)?;
            }
        }
    }
    Ok(())
}

/// Issue #220 (a stepped block, Round, the end face's outline and the
/// long edges across the width all bevelled): where a polygon's inside
/// corner turns between two strips (the end face at an inside step) and
/// a third strip runs between them on the other side (the inside step's
/// cove), the two strips' sides used to meet at one mitre point while
/// their other sides stayed a cove's width apart, so each strip's end
/// ran slantwise and the rounds pinched to a point at the corner. Here
/// the polygon's corner opens into two points, each straight across its
/// strip from the strip's other side, with a round between them about
/// the old mitre point (tangent to both strips' sides, the cove's
/// outline offset by the width): the strips sweep around the cove as
/// one even band and the corner fills as a grid. A corner where the
/// strips' other sides already meet (the end face's outline alone, a
/// picture frame's mitre) or that turns outward is left as it was.
///
/// Where an unselected edge splits that corner's flat polygon and one point
/// on that edge would fold a strip ([`Strips::unsplit_corner`]), the round is
/// drawn all the same, and the edge ends at the round's point nearest to its
/// own direction.
fn sweep_coves(facts: &Strips, build: &mut Build) -> Result<()> {
    let shape = &facts.shape;
    if shape.chamfer || shape.square || shape.shaped.is_some() {
        return Ok(());
    }
    let mut coves = Vec::new();
    for &(face, v) in build.inside.keys() {
        let corner = facts.corners[&v].iter().find(|c| c.face == face);
        coves.extend(corner.map(|c| Cove {
            v,
            a: c.prev,
            b: c.next,
            faces: (face, face),
            split: None,
        }));
    }
    for (&(v, s), id) in &build.on_edge {
        if matches!(build.defs.get(id), Some(Def::OffSplit { .. })) {
            coves.extend(facts.split_corner(v, s).filter(|c| c.faces.0 != c.faces.1));
        }
    }
    // Every round is measured before any corner opens, so the order the
    // corners come in doesn't matter.
    let mut opened = Vec::new();
    for cove in coves {
        if facts.strips_at(cove.v) >= CORNER_STRIPS
            && let Some(ends) = cove_ends(facts, build, &cove)
        {
            opened.push((cove, ends));
        }
    }
    for (cove, ends) in opened {
        open_corner(facts, build, &cove, ends)?;
    }
    Ok(())
}

/// A polygon corner at `v` between the selected edges to `a` and `b`, the
/// polygon running `a` → `v` → `b`.
struct Cove {
    v: u32,
    a: u32,
    b: u32,
    /// The polygon on `a`'s side and on `b`'s: two where the unselected edge
    /// from `v` to `split` splits a flat one.
    faces: (usize, usize),
    split: Option<u32>,
}

/// Whether a polygon's corner bends inward (or runs straight on): `ua` and
/// `ub` run along its two edges, away from it.
fn bends_in((ua, ub): (DVec3, DVec3), normal: DVec3) -> bool {
    (ua + ub).dot(ua.cross(normal) + normal.cross(ub)) <= 1e-12
}

/// How much of a strip's side an opened corner may use up at one end.
const COVE_ROOM: f64 = 0.9;

/// The corner's mitre point, and the two points it opens into; `None` where
/// it stays one point ([`sweep_coves`]).
fn cove_ends(facts: &Strips, build: &Build, cove: &Cove) -> Option<(DVec3, DVec3, DVec3)> {
    let &Cove { v, a, b, .. } = cove;
    let p = |v: u32| facts.p(v);
    // The strip's point at `v` on the polygon across its edge.
    let other_side = |edge: (u32, u32), o: u32| -> Option<u32> {
        let across = facts.face_of.get(&edge)?;
        let d = facts.corners[&v].iter().find(|d| d.face == *across)?;
        if facts.is_sel(v, d.prev) && facts.is_sel(v, d.next) {
            build.inside.get(&(d.face, v)).copied()
        } else {
            let s = if d.prev == o { d.next } else { d.prev };
            build.on_edge.get(&(v, s)).copied()
        }
    };
    let (oa, ob) = (other_side((v, a), a)?, other_side((b, v), b)?);
    if oa == ob {
        return None;
    }
    let (ua, ub) = (
        (p(a) - p(v)).try_normalize()?,
        (p(b) - p(v)).try_normalize()?,
    );
    let normal = if cove.split.is_some() {
        newell(facts.mesh, cove.faces.0) + newell(facts.mesh, cove.faces.1)
    } else {
        newell(facts.mesh, cove.faces.0)
    };
    if !bends_in((ua, ub), normal) {
        return None;
    }
    let at = |id: u32| build.out.vertices[id as usize];
    let mitre = at(cove.point(build));
    // No further than the strip's other end on this polygon: past it the
    // polygon and the strip would cross themselves. Less than all the way, so
    // no two points land on each other, and half of that where the other end
    // may open toward this one.
    let room = |face: usize, o: u32, along: DVec3| {
        let inside = build.inside.get(&(face, o));
        let corner = facts.corners[&o].iter().find(|c| c.face == face);
        let beyond = corner.map(|c| if c.prev == v { c.next } else { c.prev });
        let slid = beyond.and_then(|s| build.on_edge.get(&(o, s)));
        let end = inside.or(slid).map_or(p(o), |&id| at(id));
        let opens = corner.is_some_and(|c| {
            let toward = |s: u32| (p(s) - p(o)).normalize_or_zero();
            bends_in((toward(c.prev), toward(c.next)), normal)
        });
        let share = if opens { COVE_ROOM / 2. } else { COVE_ROOM };
        (end - mitre).dot(along) * share
    };
    let sa = (at(oa) - mitre).dot(ua).min(room(cove.faces.0, a, ua));
    let sb = (at(ob) - mitre).dot(ub).min(room(cove.faces.1, b, ub));
    let (qa, qb) = (mitre + ua * sa, mitre + ub * sb);
    let small = 1e-6 * facts.width;
    let fits = sa > small
        && sb > small
        && (qa - p(v)).dot(ua) < p(a).distance(p(v)) - small
        && (qb - p(v)).dot(ub) < p(b).distance(p(v)) - small;
    fits.then_some((mitre, qa, qb))
}

impl Cove {
    /// The new point at the corner before it opens.
    fn point(&self, build: &Build) -> u32 {
        match self.split {
            Some(s) => build.on_edge[&(self.v, s)],
            None => build.inside[&(self.faces.0, self.v)],
        }
    }

    /// How a point `x` away from the old one is made, for its UVs.
    fn def(&self, facts: &Strips, x: DVec3) -> Option<Def> {
        let &Cove { v, a, b, .. } = self;
        if let Some(s) = self.split {
            return facts.off_split(v, s, x);
        }
        let from = |o: u32| facts.p(o) - facts.p(v);
        let (ta, tb) = in_frame(from(a), from(b), x).unwrap_or((0., 0.));
        let face = self.faces.0;
        Some(Def::Inside {
            face,
            v,
            a,
            b,
            ta,
            tb,
            across: None,
        })
    }
}

/// Opens a corner into the round from `qa` to `qb` about its `mitre` point.
fn open_corner(
    facts: &Strips,
    build: &mut Build,
    cove: &Cove,
    (mitre, qa, qb): (DVec3, DVec3, DVec3),
) -> Result<()> {
    let v = cove.v;
    let old = facts.p(v);
    let rows = facts.shape.rows;
    let mut line = vec![qa];
    line.extend(profile(
        mitre,
        qa,
        qb,
        rows,
        facts.settings.depth,
        false,
        None,
    ));
    line.push(qb);
    // Where the splitting edge ends.
    let mut meets = None;
    if let Some(s) = cove.split {
        let along = facts.p(s) - old;
        let toward = |q: &DVec3| (*q - old).normalize_or_zero().dot(along);
        let nearest =
            (0..line.len()).max_by(|&i, &j| toward(&line[i]).total_cmp(&toward(&line[j])));
        let Some(at) = nearest else {
            return Ok(());
        };
        // Too short an edge to reach the round.
        if (line[at] - old).dot(along) >= along.length_squared() {
            return Ok(());
        }
        meets = Some((s, at));
    }
    let (Some(def_a), Some(def_b)) = (cove.def(facts, qa - old), cove.def(facts, qb - old)) else {
        return Ok(());
    };
    let first = cove.point(build);
    build.out.vertices[first as usize] = qa;
    build.defs.insert(first, def_a);
    let last = push_point(&mut build.out, qb)?;
    build.defs.insert(last, def_b);
    let mut ids = vec![first];
    for (k, &q) in line[1..line.len() - 1].iter().enumerate() {
        let id = push_point(&mut build.out, q)?;
        let t = (k + 1) as f64 / rows as f64;
        build.defs.insert(id, Def::Row { first, last, t });
        ids.push(id);
    }
    ids.push(last);
    let mut give = |face: usize, run: &[u32]| {
        let ends = (run[0], run[run.len() - 1]);
        build.swept.insert((face, v), ends);
        if ends.0 != ends.1 {
            build.row_cache.insert(ends, run[1..run.len() - 1].to_vec());
        }
    };
    match meets {
        Some((s, at)) => {
            give(cove.faces.0, &ids[..=at]);
            give(cove.faces.1, &ids[at..]);
            build.on_edge.insert((v, s), ids[at]);
        }
        None => give(cove.faces.0, &ids),
    }
    Ok(())
}

/// The point a polygon corner at a touched point uses next to `edge_to`.
fn strip_corner_point(
    facts: &Strips,
    swept: &BTreeMap<(usize, u32), (u32, u32)>,
    inside: &BTreeMap<(usize, u32), u32>,
    on_edge: &BTreeMap<(u32, u32), u32>,
    c: &Corner,
    v: u32,
    toward: u32,
) -> u32 {
    let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
    if let Some(&(qa, qb)) = swept.get(&(c.face, v)) {
        if toward == c.prev { qa } else { qb }
    } else if is_sel(v, c.prev) && is_sel(v, c.next) {
        inside[&(c.face, v)]
    } else if is_sel(v, toward) {
        let other = if toward == c.next { c.prev } else { c.next };
        on_edge[&(v, other)]
    } else {
        on_edge[&(v, toward)]
    }
}

/// Corner Pattern None (the tester's Maya picture, 2026-11-24): where two
/// split lines run into a point between two strips, the outline between
/// their two slid points is rounded around the old point, one segment
/// per row, so the corner can be an even grid: the rows wrap across and
/// the third strip's lines run straight up to that rounded outline. The
/// polygon between the split lines takes the rounded points.
/// No Mitering: the strips ending on a rounded outline end straight.
fn arch_outlines(facts: &Strips, build: &mut Build) -> Result<()> {
    let depth = facts.settings.depth;
    let options = &facts.settings.options;
    let touched = &facts.touched;
    let corners = &facts.corners;
    let chamfer = facts.shape.chamfer;
    let square = facts.shape.square;
    let rows = facts.shape.rows;
    let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
    let p = |v: u32| facts.p(v);
    let strips_at = |v: u32| facts.strips_at(v);
    let push = push_point;
    let Build {
        ref mut out,
        ref mut defs,
        ref mut row_cache,
        ref mut arch_ends,
        ref on_edge,
        ..
    } = *build;
    if !chamfer && !square && options.corner.rounds_outline() && rows >= 2 {
        for &v in touched {
            if strips_at(v) < 2 {
                continue;
            }
            for gap in gaps_around(v, &corners[&v], &is_sel) {
                if gap.between.len() != 2 {
                    continue;
                }
                let (Some(&a), Some(&b)) = (
                    on_edge.get(&(v, gap.between[0])),
                    on_edge.get(&(v, gap.between[1])),
                ) else {
                    continue;
                };
                if a == b || row_cache.contains_key(&(a, b)) || row_cache.contains_key(&(b, a)) {
                    continue;
                }
                let (pa, pb) = (out.vertices[a as usize], out.vertices[b as usize]);
                // A round arch centred on the old point, bulging away from
                // it (the tester's picture: Maya's None outline is a clean
                // arch; one rounded toward the old point bent the wrong way).
                let (ua, ub) = (pa - p(v), pb - p(v));
                let (ra, rb) = (ua.length(), ub.length());
                let (Some(da), Some(db)) = (ua.try_normalize(), ub.try_normalize()) else {
                    continue;
                };
                let angle = da.dot(db).clamp(-1., 1.).acos();
                if angle < 1e-6 || angle > std::f64::consts::PI - 1e-6 {
                    continue;
                }
                let arch: Vec<DVec3> = (1..rows)
                    .map(|k| {
                        let t = k as f64 / rows as f64;
                        let dir =
                            (da * ((1. - t) * angle).sin() + db * (t * angle).sin()) / angle.sin();
                        p(v) + dir * (ra + (rb - ra) * t)
                    })
                    .collect();
                let _ = depth;
                let mut ids = Vec::new();
                for (k, q) in arch.into_iter().enumerate() {
                    let id = push(out, q)?;
                    defs.insert(
                        id,
                        Def::Row {
                            first: a,
                            last: b,
                            t: (k + 1) as f64 / rows as f64,
                        },
                    );
                    ids.push(id);
                }
                row_cache.insert((a, b), ids);
                arch_ends.extend([a, b]);
            }
        }
    }
    Ok(())
}

/// Edge Bevel: the strips that read a picked profile from their other side, so
/// that a whole chain starts it on the same side as its first strip. Edge keys
/// sort by point number, so even a simple ring changes direction at its
/// closing edge. Stops at branches, where there is no one next edge. Edge
/// Chamfer has a measured rule instead (`Strips::profile_starts`).
fn reversed_strips(selected: &BTreeSet<(u32, u32)>) -> BTreeSet<(u32, u32)> {
    let mut neighbors: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(a, b) in selected {
        neighbors.entry(a).or_default().push(b);
        neighbors.entry(b).or_default().push(a);
    }
    let mut visited = BTreeSet::new();
    let mut reversed = BTreeSet::new();
    for &(a, b) in selected {
        if !visited.insert((a, b)) {
            continue;
        }
        for (mut prev, mut v, forward) in [(a, b, true), (b, a, false)] {
            while let &[left, right] = neighbors[&v].as_slice() {
                let next = if left == prev { right } else { left };
                let key = (v.min(next), v.max(next));
                if !visited.insert(key) {
                    break;
                }
                // Walking back from a, the strip runs against the walk.
                if (v > next) == forward {
                    reversed.insert(key);
                }
                prev = v;
                v = next;
            }
        }
    }
    reversed
}

/// Strip ends: at each end of a selected edge, the F1-side and F2-side
/// points with the profile rows between them, shared by pair.
fn strip_ends(facts: &Strips, build: &mut Build) -> Result<()> {
    let selected = facts.selected;
    let depth = facts.settings.depth;
    let options = &facts.settings.options;
    let corners = &facts.corners;
    let chamfer = facts.shape.chamfer;
    let face_of = &facts.face_of;
    let square = facts.shape.square;
    let rows = facts.shape.rows;
    let shaped = &facts.shape.shaped;
    let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
    let p = |v: u32| facts.p(v);
    let push = push_point;
    let Build {
        ref mut out,
        ref mut defs,
        ref mut row_cache,
        ref mut ends,
        ref swept,
        ref inside,
        ref on_edge,
        ref arch_ends,
        ..
    } = *build;
    let corner_point = |c: &Corner, v: u32, toward: u32| {
        strip_corner_point(facts, swept, inside, on_edge, c, v, toward)
    };
    let from_second = facts.profile_starts();
    let mut reversed = BTreeSet::new();
    let mut flipped = Vec::new();
    if let Some(graph) = shaped {
        reversed = reversed_strips(selected);
        flipped.extend(graph.iter().rev().map(|q| DVec2::new(1. - q.y, 1. - q.x)));
    }
    for &(x, y) in selected {
        let f1 = face_of[&(x, y)];
        let f2 = face_of[&(y, x)];
        for v in [x, y] {
            let other = if v == x { y } else { x };
            let c1 = corners[&v]
                .iter()
                .find(|c| c.face == f1)
                .copied()
                .ok_or("Missing corner")?;
            let c2 = corners[&v]
                .iter()
                .find(|c| c.face == f2)
                .copied()
                .ok_or("Missing corner")?;
            let (q1, q2) = (corner_point(&c1, v, other), corner_point(&c2, v, other));
            let rows_between = if let Some(r) = row_cache.get(&(q1, q2)) {
                r.clone()
            } else if let Some(r) = row_cache.get(&(q2, q1)) {
                r.iter().rev().copied().collect()
            } else {
                let mut ids = Vec::new();
                let (a, b) = (out.vertices[q1 as usize], out.vertices[q2 as usize]);
                // No Mitering (the tester's report, 2026-11-24: straight was
                // good but flat): a strip ending on a rounded outline keeps
                // its round, but in the upright plane through its two end
                // points, so it runs straight up into the corner. Its
                // corner is level with the outline point, straight above the
                // other end along the third strip's edge.
                let upright = (options.corner == CornerPattern::NoMitering)
                    .then(|| {
                        let (s, t) = if arch_ends.contains(&q1) {
                            (a, q2)
                        } else if arch_ends.contains(&q2) {
                            (b, q1)
                        } else {
                            return None;
                        };
                        let Some(&Def::Inside { a: ea, b: eb, .. }) = defs.get(&t) else {
                            return None;
                        };
                        let w = if ea == other { eb } else { ea };
                        let e = (p(w) - p(v)).try_normalize()?;
                        let tp = out.vertices[t as usize];
                        Some(tp + e * (s - tp).dot(e))
                    })
                    .flatten();
                // Measured where both side points lie inside their polygon's
                // corner (EBK-20), not slid along an unselected edge.
                let slid = |q: u32| {
                    arch_ends.contains(&q) || matches!(defs.get(&q), Some(Def::Edge { .. }))
                };
                let both_in_corners = !slid(q1) && !slid(q2);
                // Even Width: the side points lie as Edge Chamfer's do at
                // such a corner, so the round turns where its does.
                let even_corner =
                    facts.shape.parallel && facts.strips_at(v) >= CORNER_STRIPS && both_in_corners;
                let shape = RowShape {
                    rows,
                    depth,
                    square,
                    shaped: if reversed.contains(&(x, y)) {
                        Some(&flipped)
                    } else {
                        shaped.as_deref()
                    },
                    // Edge Bevel's ends turn about the old point
                    // (EBC-Q-RND1); where the strip turns a corner its
                    // rows are mitred first (EB-FOLD-01).
                    at_point: !chamfer && !even_corner,
                    in_cap: false,
                    // Two strips running on through a point aren't such a
                    // corner: their shared middle row is the old point
                    // itself (EBQ-09), also where they run dead straight
                    // on and have no mitre to find it (#1672).
                    // A picked profile wasn't measured there (EBK-Q06).
                    corner_slide: (!chamfer
                        && !even_corner
                        && (square || (shaped.is_none() && both_in_corners))
                        && facts.strips_at(v) >= CORNER_STRIPS)
                        .then(|| facts.width * facts.weight(v) * facts.mean_factor(v)),
                };
                let turn = turn_partner(&corners[&v], other, |s| is_sel(v, s)).map(p);
                // EBV (research 2026-12-11, V4 Square/Sharp): a Square or
                // Sharp strip's single end keeps the old point as its middle
                // row even where its side points slid down slanted edges, so
                // the strip lies in its two polygons' planes and the extra
                // edges end on the point.
                let keeps_point = square && facts.strips_at(v) == 1;
                let shape = RowShape {
                    in_cap: !chamfer
                        && turn.is_none()
                        && (keeps_point || end_in_cap(facts, v, (f1, f2), (a, b))),
                    ..shape
                };
                let points = match &facts.shape.laid {
                    Some(laid) => {
                        let starts_on_b = from_second.contains(&(x, y));
                        facts.profile_rows(laid, (v, other), (a, b), starts_on_b)
                    }
                    None => end_rows(p(v), p(other), turn, (a, b), upright, &shape),
                };
                for (k, q) in points.into_iter().enumerate() {
                    let id = push(out, q)?;
                    defs.insert(
                        id,
                        Def::Row {
                            first: q1,
                            last: q2,
                            t: (k + 1) as f64 / rows as f64,
                        },
                    );
                    ids.push(id);
                }
                row_cache.insert((q1, q2), ids.clone());
                ids
            };
            let mut run = vec![q1];
            run.extend(rows_between);
            run.push(q2);
            ends.insert((x, y, v), run);
        }
    }
    Ok(())
}

/// Extra edges into a strip's end (tester's reports, 2026-11-24 and issue
/// #3212: a flat side split by an edge into the corner). They used to keep
/// the old point (N08's kept point), which then stuck out past the round: a
/// spike. Where keeping it would fold the end over and the polygons there
/// make up one surface ([`slides_off_point`]), each extra edge ends at a new
/// point slid along it and the old point goes (CSP-01..03); Edge Chamfer on
/// a flat top ends them on the strip instead (CSP-20).
///
/// Elsewhere the end's profile runs across them: each such edge ends where
/// it crosses the profile, the polygons between share the profile, and the
/// point goes. If any of them misses the profile (too short, or leaving the
/// surface), the point is kept.
fn extra_edge_crossings(facts: &Strips, build: &mut Build) -> Result<()> {
    let p = |v: u32| facts.p(v);
    let push = push_point;
    let Build {
        ref mut out,
        ref mut defs,
        ref mut on_edge,
        ref mut kept,
        ref mut ext_runs,
        ref ends,
        ref across,
        ..
    } = *build;
    for (&v, edges) in across.iter() {
        let Some(run) = ends.iter().find(|(k, _)| k.2 == v).map(|(_, r)| r.clone()) else {
            kept.insert(v);
            continue;
        };
        let line: Vec<DVec3> = run.iter().map(|&id| out.vertices[id as usize]).collect();
        let hits: Option<Vec<(u32, usize, f64, f64)>> = edges
            .iter()
            .map(|&s| crossing(p(v), p(s), &line).map(|(seg, u, t)| (s, seg, u, t)))
            .collect();
        let folds = folds_under(facts, out, on_edge, v, &run);
        if facts.shape.chamfer {
            if folds && hits.is_some() {
                let (end, _) = ends_in_cap_order(facts, on_edge, v, &run);
                on_edge.extend(edges.iter().map(|&s| ((v, s), end)));
                seen_across_flat(facts, defs, out.vertices[end as usize], v, end);
            } else if folds && slides_off_point(facts, v) && slide_fits(facts, v, edges) {
                slide_extra_edges(facts, out, defs, on_edge, v, edges)?;
            } else {
                kept.insert(v);
            }
            continue;
        }
        if folds && slides_off_point(facts, v) && slide_fits(facts, v, edges) {
            slide_extra_edges(facts, out, defs, on_edge, v, edges)?;
            continue;
        }
        let Some(mut hits) = hits else {
            if folds && slides_under_cap(facts) {
                slide_extra_edges(facts, out, defs, on_edge, v, edges)?;
            } else if let Some(through) = row_through_point(out, &run, p(v)) {
                // EBS-10: Square and Sharp rows run through the original
                // edge, so the end's middle point is the old point itself.
                // The extra edges end on it and nothing is left to close.
                for &s in edges {
                    on_edge.entry((v, s)).or_insert(through);
                }
            } else {
                kept.insert(v);
            }
            continue;
        };
        hits.sort_by(|a, b| (a.1, a.2).partial_cmp(&(b.1, b.2)).unwrap());
        let mut ext = vec![run[0]];
        for seg in 0..run.len() - 1 {
            for &(s, _, u, t) in hits.iter().filter(|h| h.1 == seg) {
                let id = if u <= CROSS_SNAP {
                    run[seg]
                } else if u >= 1. - CROSS_SNAP {
                    run[seg + 1]
                } else {
                    let id = push(out, p(v) + (p(s) - p(v)) * t)?;
                    let flat = Vec::new();
                    defs.insert(id, Def::Edge { v, s, t, flat });
                    ext.push(id);
                    id
                };
                on_edge.insert((v, s), id);
            }
            ext.push(run[seg + 1]);
        }
        ext.dedup();
        ext_runs.push(ext);
    }
    Ok(())
}

/// Jason's report (2026-12-02) and its reference (EBS-01..06): a side edge
/// of a box whose top was bevelled into a sloped cap. The cap's slope
/// corner edge runs up from the strip's end point and misses the end
/// profile. Keeping the point there and closing the gap with a polygon
/// folds it under the cap (a flat polygon facing down, seen as a dark
/// notch). Whether it would: the triangle from the point to the end's two
/// side points, wound against the cap polygon holding the first side
/// edge, faces away from the cap polygons around the point.
fn folds_under(
    facts: &Strips,
    out: &Mesh,
    on_edge: &BTreeMap<(u32, u32), u32>,
    v: u32,
    run: &[u32],
) -> bool {
    let cap: DVec3 = facts
        .cap_corners(v)
        .iter()
        .map(|c| newell(facts.mesh, c.face))
        .sum();
    // Only the end's two side points set which way the gap faces (a row
    // through the original edge, as Square's, lies on the point itself).
    let (a, b) = ends_in_cap_order(facts, on_edge, v, run);
    let q = |id: u32| out.vertices[id as usize];
    let fill = (q(a) - facts.p(v)).cross(q(b) - facts.p(v));
    fill.dot(cap) < 0.
}

/// The two side points of a strip's end, in the order the cap polygons
/// around `v` meet them: a cap polygon runs into the corner along the first
/// one's side edge, so the fill runs v → first → second.
fn ends_in_cap_order(
    facts: &Strips,
    on_edge: &BTreeMap<(u32, u32), u32>,
    v: u32,
    run: &[u32],
) -> (u32, u32) {
    let (a, b) = (run[0], run[run.len() - 1]);
    let side = on_edge
        .iter()
        .find(|&(&(from, _), &id)| from == v && id == a)
        .map(|(&(_, s), _)| s);
    if facts.cap_corners(v).iter().any(|c| Some(c.prev) == side) {
        (a, b)
    } else {
        (b, a)
    }
}

/// The flat top's other polygons take the strip's side point `end` (at `q`) as
/// a corner too: notes how they see it, for their UVs and other corner values.
fn seen_across_flat(facts: &Strips, defs: &mut BTreeMap<u32, Def>, q: DVec3, v: u32, end: u32) {
    let Some(Def::Edge { s, flat, .. }) = defs.get_mut(&end) else {
        return;
    };
    let from = |to: DVec3| to - facts.p(v);
    for c in facts.cap_corners(v) {
        if c.prev == *s || c.next == *s {
            continue;
        }
        if let Some((ta, tb)) = in_frame(from(facts.p(c.prev)), from(facts.p(c.next)), from(q)) {
            let seen = Seen {
                face: c.face,
                a: c.prev,
                ta,
                tb,
            };
            flat.push((seen, c.next));
        }
    }
}

/// Whether the extra edges at a strip's end slide off the old point.
/// Measured: Round at one segment in Inset mode always (EBS-01..06,
/// CSP-01..03) and at every segment count on a flat top. On a top bent at
/// the extra edges the reference keeps the point, which leaves a spike;
/// Operandi is cleaner there on purpose (Jason, 2027-01-01, issue #3212), and
/// so is Edge Chamfer. A steep cap keeps its measured end (EBS-07..10), so
/// the polygons must make up one surface: [`ONE_SURFACE_DEGREES`].
fn slides_off_point(facts: &Strips, v: u32) -> bool {
    if facts.shape.square {
        return false;
    }
    if !facts.shape.chamfer && slides_under_cap(facts) {
        return true;
    }
    let limit = ONE_SURFACE_DEGREES.to_radians().cos();
    let cap = facts.cap_corners(v);
    cap.iter().all(|c| {
        cap.iter()
            .filter(|d| d.prev == c.next)
            .all(|d| newell(facts.mesh, c.face).dot(newell(facts.mesh, d.face)) > limit)
    })
}

/// Polygons that bend less than this at their shared edge count as one
/// surface, as in [`Strips::slide_ok`]. The measured steep caps (EBS-08) bend
/// 60° there; where between the two a cap should start to keep its corner is
/// our own choice (CSP-Q01).
const ONE_SURFACE_DEGREES: f64 = 45.;

/// Whether each extra edge has room for its point: short of its far end, or
/// of its middle where something slides along it from that end too.
fn slide_fits(facts: &Strips, v: u32, edges: &[u32]) -> bool {
    let distance = facts.width * facts.weight(v) * facts.mean_factor(v);
    edges.iter().all(|&s| {
        let len = facts.p(s).distance(facts.p(v));
        let room = if facts.touched.contains(&s) {
            len / 2.
        } else {
            len
        };
        distance < room - 1e-9
    })
}

/// The point of an end profile's inner rows that sits on `at` (the old
/// point), if one does: Square's and Sharp's middle row.
fn row_through_point(out: &Mesh, run: &[u32], at: DVec3) -> Option<u32> {
    let inner = run.get(1..run.len().saturating_sub(1))?;
    inner
        .iter()
        .copied()
        .find(|&id| out.vertices[id as usize].distance(at) <= ON_POINT)
}

/// How near a row point must be to the old point to count as on it (m);
/// row points through the original edge are computed from it, so only
/// rounding separates them.
const ON_POINT: f64 = 1e-9;

/// EBS-07: only a Round strip of one segment in Inset mode slides its end
/// up under a cap (EBS-01..06). More segments and Width mode keep the old
/// point and close the end with one flat polygon at the rim (EBS-08/09);
/// Square and Sharp keep it and need no end polygon, their rows already
/// meeting on it (EBS-10).
fn slides_under_cap(facts: &Strips) -> bool {
    let settings = facts.settings;
    settings.rows == 1
        && settings.options.shape == EdgeBevelShape::Round
        && settings.options.mode == EdgeBevelMode::Inset
}

/// EBS-02, CSP-02: each extra edge into the strip's end gets a point
/// slid the strip's width along it (as an end point slides along its side
/// edges), and the old point goes. The opening between the strip's end
/// and those points is filled as usual (EBS-03: one triangle at one
/// segment); the cap polygons take the new points (EBS-04).
fn slide_extra_edges(
    facts: &Strips,
    out: &mut Mesh,
    defs: &mut BTreeMap<u32, Def>,
    on_edge: &mut BTreeMap<(u32, u32), u32>,
    v: u32,
    edges: &[u32],
) -> Result<()> {
    let options = &facts.settings.options;
    let distance = facts.width * facts.weight(v) * facts.mean_factor(v);
    for &s in edges {
        // `across` lists an edge once per cap polygon beside it.
        if on_edge.contains_key(&(v, s)) {
            continue;
        }
        let len = facts.p(s).distance(facts.p(v));
        let distance = if options.stop_at_edge && distance >= len - 1e-9 {
            if !options.auto_weld {
                return Err(facts.past_end());
            }
            len
        } else {
            distance
        };
        let t = distance / len;
        let id = push_point(out, facts.p(v) + (facts.p(s) - facts.p(v)) * t)?;
        let flat = Vec::new();
        defs.insert(id, Def::Edge { v, s, t, flat });
        on_edge.insert((v, s), id);
    }
    Ok(())
}

/// The points of an extended end profile strictly between `a` and `b`,
/// in that order (none when no extended profile holds both).
fn ext_between(ext_runs: &[Vec<u32>], a: u32, b: u32) -> Vec<u32> {
    ext_runs
        .iter()
        .find_map(|run| {
            let ia = run.iter().position(|&x| x == a)?;
            let ib = run.iter().position(|&x| x == b)?;
            Some(if ia < ib {
                run[ia + 1..ib].to_vec()
            } else {
                run[ib + 1..ia].iter().rev().copied().collect()
            })
        })
        .unwrap_or_default()
}

/// Profile between two points around a touched point, if they end a strip.
fn profile_between(
    profile_in_ends: bool,
    row_cache: &BTreeMap<(u32, u32), Vec<u32>>,
    ext_runs: &[Vec<u32>],
    a: u32,
    b: u32,
) -> Vec<u32> {
    if !profile_in_ends {
        return Vec::new();
    }
    row_cache
        .get(&(a, b))
        .cloned()
        .or_else(|| {
            row_cache
                .get(&(b, a))
                .map(|r| r.iter().rev().copied().collect())
        })
        .unwrap_or_else(|| ext_between(ext_runs, a, b))
}

/// Rebuild every polygon around touched points. `from_corner` keeps, for
/// each rebuilt polygon, the source corner each new corner came from, so
/// corner normal maps follow.
fn rebuild_polygons(facts: &Strips, build: &mut Build) {
    let mesh = facts.mesh;
    let touched = &facts.touched;
    let profile_in_ends = facts.shape.profile_in_ends;
    let is_sel = |a: u32, b: u32| facts.is_sel(a, b);
    let Build {
        ref mut out,
        ref mut from_corner,
        ref on_edge,
        ref inside,
        ref swept,
        ref row_cache,
        ref ext_runs,
        ..
    } = *build;
    let between = |a: u32, b: u32| profile_between(profile_in_ends, row_cache, ext_runs, a, b);
    for (fi, face) in mesh.faces.iter().enumerate() {
        let n = face.vertices.len();
        if !face.vertices.iter().any(|v| touched.contains(v)) {
            continue;
        }
        let mut cycle = Vec::with_capacity(n + 4);
        let sources = from_corner.entry(fi).or_default();
        for i in 0..n {
            let v = face.vertices[i];
            // The corners added since the last step came from corner i - 1.
            sources.resize(cycle.len(), i.saturating_sub(1));
            if !touched.contains(&v) {
                cycle.push(v);
                continue;
            }
            let c = Corner {
                face: fi,
                prev: face.vertices[(i + n - 1) % n],
                next: face.vertices[(i + 1) % n],
            };
            // Issue #220: the corner opened around a cove, or this polygon's
            // part of one.
            if let Some(&(qa, qb)) = swept.get(&(fi, v)) {
                cycle.push(qa);
                if qa != qb {
                    cycle.extend(row_cache[&(qa, qb)].iter().copied());
                    cycle.push(qb);
                }
                continue;
            }
            let (sp, sn) = (is_sel(v, c.prev), is_sel(v, c.next));
            match (sp, sn) {
                (true, true) => cycle.push(inside[&(fi, v)]),
                (true, false) => cycle.push(on_edge[&(v, c.next)]),
                (false, true) => cycle.push(on_edge[&(v, c.prev)]),
                (false, false) => match (on_edge.get(&(v, c.prev)), on_edge.get(&(v, c.next))) {
                    // Both edges end at one mitred meeting point.
                    (Some(&a), Some(&b)) if a == b => cycle.push(a),
                    (Some(&a), Some(&b)) => {
                        cycle.push(a);
                        cycle.extend(between(a, b));
                        cycle.push(b);
                    }
                    // Edge Chamfer keeps the point on edges away from the
                    // strips.
                    (Some(&a), None) => cycle.extend([a, v]),
                    (None, Some(&b)) => cycle.extend([v, b]),
                    (None, None) => cycle.push(v),
                },
            }
        }
        sources.resize(cycle.len(), n - 1);
        out.faces[fi].vertices = cycle;
    }
}

/// Strips, rows from the F1 side (first) to the F2 side.
fn strip_faces(facts: &Strips, build: &mut Build) {
    let selected = facts.selected;
    let face_of = &facts.face_of;
    let square = facts.shape.square;
    let rows = facts.shape.rows;
    let Build {
        ref mut new_faces,
        ref mut strip_edges,
        ref mut through_corner,
        ref mut strips,
        ref ends,
        ref ext_runs,
        ..
    } = *build;
    let ext_between = |a: u32, b: u32| ext_between(ext_runs, a, b);
    for &(x, y) in selected {
        let (f1, f2) = (face_of[&(x, y)], face_of[&(y, x)]);
        let (ra, rb) = (&ends[&(x, y, x)], &ends[&(x, y, y)]);
        for k in 0..rows as usize {
            // A row's end edge takes the points where extra edges cross the
            // profile there, so the end polygons meet it without gaps.
            let mut quad = vec![rb[k], ra[k]];
            quad.extend(ext_between(ra[k], ra[k + 1]));
            quad.extend([ra[k + 1], rb[k + 1]]);
            quad.extend(ext_between(rb[k + 1], rb[k]));
            for i in 0..quad.len() {
                strip_edges.insert(edge_key(quad[i], quad[(i + 1) % quad.len()]));
            }
            new_faces.push((quad, vec![f1, f2]));
            strips.push((x, y, f1, f2));
        }
        if square {
            through_corner.insert(edge_key(ra[1], rb[1]));
        }
    }
}

/// Which touched point each new point belongs to.
fn new_point_owners(build: &Build) -> BTreeMap<u32, u32> {
    let Build {
        on_edge,
        inside,
        swept,
        row_cache,
        kept,
        ..
    } = build;
    let mut local: BTreeMap<u32, u32> = BTreeMap::new();
    for (&(v, _), &id) in on_edge.iter() {
        local.insert(id, v);
    }
    for (&(_, v), &id) in inside.iter() {
        local.insert(id, v);
    }
    for (&(_, v), &(first, last)) in swept.iter() {
        local.insert(first, v);
        local.insert(last, v);
    }
    for (&(a, _), ids) in row_cache.iter() {
        let v = local[&a];
        for &id in ids {
            local.insert(id, v);
        }
    }
    for &v in kept.iter() {
        local.insert(v, v);
    }
    local
}

/// Only half-edges between new points are read below, so only those
/// are counted (a whole-mesh map here was most of a drag frame).
fn half_edge_uses(
    out: &Mesh,
    new_faces: &[(Vec<u32>, Vec<usize>)],
    local: &BTreeMap<u32, u32>,
) -> BTreeMap<(u32, u32), usize> {
    let mut used: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for f in out
        .faces
        .iter()
        .map(|f| &f.vertices)
        .chain(new_faces.iter().map(|(v, _)| v))
    {
        for i in 0..f.len() {
            let (a, b) = (f[i], f[(i + 1) % f.len()]);
            if local.contains_key(&a) && local.contains_key(&b) {
                *used.entry((a, b)).or_default() += 1;
            }
        }
    }
    used
}

fn is_row(defs: &BTreeMap<u32, Def>, id: &u32) -> bool {
    matches!(defs.get(id), Some(Def::Row { .. }))
}

/// Fill a three-way corner's opening by the Corner Pattern (EBC-Q-CP1).
/// Returns whether it took the measured patch (`corner_patch`).
fn fill_three_way(
    facts: &Strips,
    build: &mut Build,
    v: u32,
    layout_ring: &[u32],
    n: usize,
    homes: &[usize],
) -> Result<bool> {
    let mesh = facts.mesh;
    let options = &facts.settings.options;
    let face_of = &facts.face_of;
    let p = |v: u32| facts.p(v);
    let Build {
        ref mut out,
        ref mut defs,
        ref mut new_faces,
        ref ends,
        ..
    } = *build;
    // The pole: the strip corner across from the one strip
    // whose edge turns the other way (the L's inner
    // vertical edge among two outer top edges), else the
    // first.
    let convex: Vec<Option<bool>> = (0..3)
        .map(|t| {
            let (e0, e1) = (layout_ring[t * n], layout_ring[((t + 1) * n) % (3 * n)]);
            ends.iter()
                .find(|(key, run)| {
                    key.2 == v
                        && ((run[0] == e0 && run[run.len() - 1] == e1)
                            || (run[0] == e1 && run[run.len() - 1] == e0))
                })
                .map(|(&(x, y, _), _)| {
                    let f2 = &mesh.faces[face_of[&(y, x)]].vertices;
                    let c2 = f2.iter().map(|&i| p(i)).sum::<DVec3>() / f2.len() as f64;
                    (c2 - p(x)).dot(newell(mesh, face_of[&(x, y)])) < 0.
                })
        })
        .collect();
    let odd = (0..3).find(|&t| {
        convex[t].is_some()
            && (0..3)
                .filter(|&u| u != t)
                .all(|u| convex[u].is_some() && convex[u] != convex[t])
    });
    let pole = odd.map_or(0, |t| (t + 2) % 3);
    if options.corner == CornerPattern::Patch {
        // Maya's Patch on an inner corner: the same wide
        // sides as Radial, filled with the measured grid.
        if odd.is_some() && n.is_multiple_of(2) && widen_sides(layout_ring, n, pole, out, |_| 1.) {
            corner_patch_wrapped(layout_ring, n, pole, out, defs, new_faces, homes)?;
        } else {
            let center = PatchCenter::of(facts, v, layout_ring, n, build);
            let Build {
                out,
                defs,
                new_faces,
                ..
            } = build;
            corner_patch(layout_ring, n, center, out, defs, new_faces, homes)?;
            return Ok(true);
        }
    } else {
        corner_fill(
            layout_ring,
            n,
            pole,
            odd.is_some(),
            options.corner,
            out,
            defs,
            new_faces,
            homes,
        )?;
    }
    Ok(false)
}

/// Per polygon of a corner patch where strips of `n` rows meet, in the order
/// `corner_patch` makes them, the source polygons it lies nearest to. A
/// corner's grid lies by that corner's polygon; with odd `n` the quads
/// between two grids are as near to both, and the central polygon to all.
/// `polygons` are the strip corners' polygons.
fn patch_nearest(polygons: &[usize], n: usize) -> Vec<Vec<usize>> {
    let m = n / 2;
    let grids = polygons.iter().flat_map(|&p| vec![vec![p]; m * m]);
    let mut near: Vec<Vec<usize>> = grids.collect();
    if n % 2 == 1 {
        let k = polygons.len();
        near.extend((0..k).flat_map(|i| vec![vec![polygons[i], polygons[(i + 1) % k]]; m]));
        near.push(polygons.to_vec());
    }
    near
}

/// Close one opening `ring` around touched point `v`: a patch of quads
/// where strips with rows meet, a triangle fan at a fanned end, else one
/// polygon.
fn fill_opening(facts: &Strips, build: &mut Build, v: u32, mut ring: Vec<u32>) -> Result<()> {
    let options = &facts.settings.options;
    let corners = &facts.corners;
    let chamfer = facts.shape.chamfer;
    let square = facts.shape.square;
    let rows = facts.shape.rows;
    let fan_ends = facts.shape.fan_ends;
    let push = push_point;
    let Build {
        ref mut out,
        ref mut defs,
        ref mut new_faces,
        ref mut from_corner,
        ref beyond,
        ..
    } = *build;
    let homes: Vec<usize> = corners[&v].iter().map(|c| c.face).collect();
    let n = rows as usize;
    // EBC-J-05 / EBC-B3-04: where strips with two or more rows meet,
    // a patch of quads. The opening runs strip corner, profile rows,
    // strip corner… An unselected edge between two strips (a split
    // line of the polygons around the point, the tester's L-shape,
    // 2026-11-24) adds a second corner point there; such a run of
    // corner points is laid out as one corner (their mean) and its
    // points go back into the polygon that takes that corner.
    // Before, such an opening was closed by one polygon whatever
    // the Corner Pattern.
    let layout = if n >= 2 && (!square || n == 2) {
        corner_layout(&ring, n, |id| is_row(defs, id))
    } else {
        None
    };
    if let Some((ring, runs)) = layout {
        // One stand-in point per run of corner points.
        let mut layout_ring = ring.clone();
        let mut stand_ins: Vec<(u32, Vec<u32>)> = Vec::new();
        for (at, run) in runs.iter().rev() {
            let w = 1. / run.len() as f64;
            let comb: Comb = run.iter().map(|&id| (id, w)).collect();
            let position = run
                .iter()
                .map(|&id| out.vertices[id as usize] * w)
                .sum::<DVec3>();
            let id = push(out, position)?;
            defs.insert(id, Def::Blend(comb));
            layout_ring.splice(*at..*at + run.len(), [id]);
            stand_ins.push((id, run.clone()));
        }
        let first_new = new_faces.len();
        // Corner Pattern (EBC-Q-CP1): Edge Bevel's other fills for a
        // Round corner; Patch is the measured one below.
        let three = layout_ring.len() == 3 * n && stand_ins.is_empty();
        let four = layout_ring.len() == 4 * n && stand_ins.is_empty();
        let mut measured_patch = false;
        if !chamfer && !square && options.corner.rounds_outline() && four {
            // None with its rounded outline: an even n × n grid.
            corner_grid(&layout_ring, n, out, defs, new_faces, &homes)?;
        } else if !chamfer
            && !square
            && three
            && matches!(
                options.corner,
                CornerPattern::Radial
                    | CornerPattern::Uniform
                    | CornerPattern::Pinch
                    | CornerPattern::Patch
            )
            && (options.corner != CornerPattern::Patch || stand_ins.is_empty())
        {
            measured_patch = fill_three_way(facts, build, v, &layout_ring, n, &homes)?;
        } else {
            let center = if stand_ins.is_empty() {
                PatchCenter::of(facts, v, &layout_ring, n, build)
            } else {
                PatchCenter::straight(facts, v)
            };
            let Build {
                out,
                defs,
                new_faces,
                ..
            } = &mut *build;
            corner_patch(&layout_ring, n, center, out, defs, new_faces, &homes)?;
            measured_patch = true;
            // Each stand-in's polygon takes its run's points instead,
            // in the opening's order.
            for (id, run) in &stand_ins {
                for (face, _) in new_faces[first_new..].iter_mut() {
                    let Some(i) = face.iter().position(|x| x == id) else {
                        continue;
                    };
                    let before = face[(i + face.len() - 1) % face.len()];
                    let ri = ring.iter().position(|x| *x == run[0]).unwrap_or(0);
                    let ring_before = ring[(ri + ring.len() - 1) % ring.len()];
                    let mut ids = run.clone();
                    if before != ring_before {
                        ids.reverse();
                    }
                    face.splice(i..=i, ids);
                }
            }
        }
        // Each strip corner's polygon, where every one lies inside one.
        let polygon_of = |id: u32| {
            let inside = |c: &&Corner| build.inside.get(&(c.face, v)) == Some(&id);
            corners[&v].iter().find(inside).map(|c| c.face)
        };
        let polygons: Option<Vec<usize>> = layout_ring
            .iter()
            .step_by(n)
            .map(|&id| polygon_of(id))
            .collect();
        if let Some(polygons) = polygons.filter(|_| measured_patch) {
            let near = patch_nearest(&polygons, n);
            let pieces = near.into_iter().map(|near| Piece { at: v, near });
            build.pieces.extend(pieces);
        }
        return Ok(());
    }
    if let Some(apex) = ring.iter().position(|id| beyond.contains(id))
        && fan_ends
        && ring.len() > 3
    {
        ring.rotate_left(apex);
        for i in 1..ring.len() - 1 {
            new_faces.push((vec![ring[0], ring[i], ring[i + 1]], homes.clone()));
        }
        return Ok(());
    }
    let at_point = (chamfer && !square).then(|| parted_at_point(out, &ring, v, facts.p(v)));
    for ring in at_point.flatten().unwrap_or_else(|| vec![ring]) {
        if ring.len() >= 3 && !flat_opening(out, &ring, new_faces, from_corner) {
            new_faces.push((ring, homes.clone()));
        }
    }
    Ok(())
}

/// The opening at an end whose middle row lies on the kept point `v`, as one
/// ring on each side of the point (`rows_on_point_welds` makes the two
/// points one). `None` when no row lies there.
fn parted_at_point(out: &Mesh, ring: &[u32], v: u32, at: DVec3) -> Option<Vec<Vec<u32>>> {
    let start = ring.iter().position(|&id| id == v)?;
    let mut ring = ring.to_vec();
    ring.rotate_left(start);
    let row = row_through_point(out, &ring, at)?;
    let middle = ring.iter().position(|&id| id == row)?;
    let mut after = ring.split_off(middle);
    after[0] = v;
    Some(vec![ring, after])
}

/// Close what is left open around each touched point: half-edges between
/// its new points used once, reversed and chained.
fn close_openings(facts: &Strips, build: &mut Build) -> Result<()> {
    let what = facts.what;
    let on_border = |v: u32| facts.on_border(v);
    let local = new_point_owners(build);
    let used = half_edge_uses(&build.out, &build.new_faces, &local);
    // Sorted by source point once: looking through every half-edge again at
    // each point took minutes with every edge of a dense mesh selected.
    let mut open_at: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
    for (&(a, b), &count) in &used {
        if count == 1
            && !used.contains_key(&(b, a))
            && let Some(&v) = local.get(&a)
            && local.get(&b) == Some(&v)
        {
            open_at.entry(v).or_default().push((a, b));
        }
    }
    for &v in &facts.touched {
        let mut next: BTreeMap<u32, u32> = BTreeMap::new();
        for &(a, b) in open_at.get(&v).into_iter().flatten() {
            // The opening runs against the existing polygons.
            if next.insert(b, a).is_some() {
                return Err(format!("{what} can't close the opening at a point here"));
            }
        }
        let border = on_border(v);
        'rings: while let Some((&start, _)) = next.iter().next() {
            let mut ring = vec![start];
            let mut at = next.remove(&start).unwrap_or(start);
            while at != start {
                ring.push(at);
                match next.remove(&at) {
                    Some(n) => at = n,
                    None if border => continue 'rings,
                    None => return Err(format!("{what} left an open gap at a point")),
                }
            }
            fill_opening(facts, build, v, ring)?;
            let pieces = build.new_faces.len() - build.strips.len();
            let near = Vec::new();
            build.pieces.resize(pieces, Piece { at: v, near });
        }
    }
    Ok(())
}

/// Carry the maps over, weld, clean up and work out the selection. Also
/// returns the number each point of the built mesh has now, if it's left.
fn finish(
    facts: &Strips,
    build: Build,
    closed: Vec<(Vec<u32>, DVec3)>,
) -> Result<(EdgeBevelResult, Vec<Option<u32>>)> {
    let mesh = facts.mesh;
    let width = facts.width;
    let what = facts.what;
    let options = &facts.settings.options;
    let corners = &facts.corners;
    let chamfer = facts.shape.chamfer;
    let rows = facts.shape.rows;
    let touched = facts.touched.clone();
    let Build {
        mut out,
        defs,
        new_faces,
        from_corner,
        strips,
        pieces,
        on_edge,
        stopped,
        kept,
        mut strip_edges,
        mut through_corner,
        ..
    } = build;
    let copied = copied_polygons(facts, &strips, &pieces);
    let homes = append_new_faces(mesh, options, &mut out, new_faces, &copied);
    let rebuilt = Rebuilt {
        mesh,
        defs: &defs,
        homes: &homes,
        from_corner: &from_corner,
    };
    carry_uvs(rebuilt, &mut out, &strips, corners, chamfer);
    carry_maps(rebuilt, &mut out);
    let invalid = |e: String| format!("{what} produced an invalid mesh ({e}); nothing changed");
    let renumber = |edges: &BTreeSet<(u32, u32)>, map: &dyn Fn(u32) -> Option<u32>| {
        edges
            .iter()
            .filter_map(|&(x, y)| Some((map(x)?, map(y)?)))
            .filter(|&(x, y)| x != y)
            .map(|(x, y)| edge_key(x, y))
            .collect::<BTreeSet<_>>()
    };
    let mut touched = touched;
    let mut welded_to: Option<Vec<Option<u32>>> = None;
    let mut groups = closed;
    if options.auto_weld || stopped {
        // New points that landed on another point (Stop At Edge, coincident
        // ends) merge with it; the lower index survives. Polygons that
        // collapse onto merged points are removed by the weld, so the mesh
        // is checked after it.
        let near = weldable(mesh, &out, &on_edge, &touched, &kept);
        if chamfer {
            weld_groups(&out, near, width, &mut groups);
        } else {
            join_met(&out, near, MET_TOLERANCE * width, &mut groups);
        }
    }
    let joins = !chamfer && options.auto_weld;
    if joins || !groups.is_empty() {
        // The weld keeps unused points, so the touched ones are
        // removed below under their new numbers.
        let (welded, remap, parted) = if joins {
            let first_new = mesh.vertices.len() as u32;
            let joined = edge_bevel_flat::join(&out, &groups, first_new, what)?;
            (joined.mesh, joined.points, joined.parted)
        } else {
            let (welded, remap) = crate::edge_commands::weld(&out, &groups, what)
                .map_err(|e| format!("{what} with Auto Weld: {e}"))?;
            (welded, remap, Vec::new())
        };
        let to_welded = |x: u32| remap[x as usize];
        strip_edges = renumber(&strip_edges, &to_welded);
        through_corner = renumber(&through_corner, &to_welded);
        for (side, points) in parted {
            for edges in [&mut strip_edges, &mut through_corner] {
                if edges.remove(&side) {
                    edges.extend(points.windows(2).map(|w| edge_key(w[0], w[1])));
                }
            }
        }
        touched = touched.iter().filter_map(|&v| remap[v as usize]).collect();
        out = welded;
        welded_to = Some(remap);
    }
    out.validate().map_err(invalid)?;
    let cleaned = crate::mesh_cleanup::remove_unreferenced(&out, Some(&touched))?;
    let mut new_of_old = vec![None; out.vertices.len()];
    for (new, &old) in cleaned.survivors.iter().enumerate() {
        new_of_old[old] = Some(new as u32);
    }
    let to_cleaned = |x: u32| new_of_old[x as usize];
    let strip_edges = renumber(&strip_edges, &to_cleaned);
    let through_corner = renumber(&through_corner, &to_cleaned);
    let mesh_out = cleaned.mesh;
    let strip_edges: Vec<(u32, u32)> = strip_edges.into_iter().collect();
    let selected_after = if !chamfer && rows == 1 {
        // EBC-B3-03/06 (EBC-O-E3-03, EBC-O-E3-06): a one-row Edge Bevel
        // selects every edge between two new points: the strips, the
        // polygons closing their ends, and an end polygon's side that now
        // runs between two new points. With more rows only the strips'
        // outer sides are measured (EBC-O-E3-02/04), so those keep the
        // strip edges.
        edges_between_new(&mesh_out, &cleaned.survivors, mesh.vertices.len())
    } else if !chamfer {
        strip_edges.clone()
    } else {
        through_corner.into_iter().collect()
    };
    let now = match welded_to {
        Some(remap) => remap.iter().map(|&x| to_cleaned(x?)).collect(),
        None => new_of_old,
    };
    let result = EdgeBevelResult {
        mesh: mesh_out,
        strip_edges,
        selected_after,
    };
    Ok((result, now))
}

impl crate::edges::edge_strip_side::Bevelled for Strips<'_> {
    fn chamfer(&self) -> bool {
        self.shape.chamfer
    }
    fn rows(&self) -> usize {
        self.shape.rows as usize
    }
    fn polygon_along(&self, a: u32, b: u32) -> usize {
        self.face_of[&(a, b)]
    }
    fn next(&self, v: u32, other: u32) -> Option<u32> {
        turn_partner(&self.corners[&v], other, |s| self.is_sel(v, s))
    }
    fn selected_at(&self, v: u32) -> BTreeSet<u32> {
        let sides = self.corners[&v].iter().flat_map(|c| [c.prev, c.next]);
        sides.filter(|&s| self.is_sel(v, s)).collect()
    }
    fn on_border(&self, v: u32) -> bool {
        Strips::on_border(self, v)
    }
    fn around(&self, v: u32) -> BTreeSet<usize> {
        self.corners[&v].iter().map(|c| c.face).collect()
    }
    fn corners(&self, polygon: usize) -> &[u32] {
        &self.mesh.faces[polygon].vertices
    }
}

/// Per new polygon, the polygon it copies its material, part and sets from,
/// where that was measured (`edge_strip_side.rs`).
fn copied_polygons(
    facts: &Strips,
    strips: &[(u32, u32, usize, usize)],
    pieces: &[Piece],
) -> Vec<Option<usize>> {
    // Neither a Mesh Stack step nor a profile standing on its strip was.
    if facts.settings.options.stack_step || facts.shape.laid.is_some() {
        return Vec::new();
    }
    let copied = crate::edges::edge_strip_side::Copied::new(facts, facts.selected);
    let rows = facts.shape.rows as usize;
    let of_strips = strips
        .iter()
        .enumerate()
        .map(|(k, &(x, y, ..))| copied.strip((x, y), k % rows));
    let of_pieces = pieces.iter().map(|p| copied.piece(p.at, &p.near));
    of_strips.chain(of_pieces).collect()
}

/// Append the new polygons. Material, part and polygon sets come from the
/// polygon in `copied`, or else, like the rest, from their first home.
/// Returns each new polygon's homes (the source polygons it lies on).
fn append_new_faces(
    mesh: &Mesh,
    options: &crate::edge_bevel::EdgeBevelOptions,
    out: &mut Mesh,
    new_faces: Vec<(Vec<u32>, Vec<usize>)>,
    copied: &[Option<usize>],
) -> Vec<Vec<usize>> {
    let templates: Vec<usize> = new_faces
        .iter()
        .enumerate()
        .map(|(k, (_, homes))| copied.get(k).copied().flatten().unwrap_or(homes[0]))
        .collect();
    for ((vertices, homes), &tagged) in new_faces.iter().zip(&templates) {
        let template = homes[0];
        let tags = &mesh.faces[tagged];
        let mut face = Face {
            vertices: vertices.clone(),
            uv: None,
            material: tags.material,
            material_label: tags.material_label,
            part: tags.part,
            ..mesh.faces[template].clone()
        };
        if options.use_material {
            face.material = options.material.as_str().into();
            face.material_label = Some(options.material.as_str().into());
        }
        out.faces.push(face);
        if !mesh.attributes.smoothing_labels.is_empty() {
            out.attributes
                .smoothing_labels
                .push(mesh.attributes.smoothing_labels[template].clone());
        }
        if !mesh.attributes.representations.is_empty() {
            out.attributes
                .representations
                .push(mesh.attributes.representations[template]);
        }
    }
    let homes: Vec<Vec<usize>> = new_faces.into_iter().map(|(_, h)| h).collect();
    // New polygons join the polygon sets of the polygon they copy
    // (which also gives their material), as Edge Extrude's new polygons do.
    for (k, &from) in templates.iter().enumerate() {
        let index = (mesh.faces.len() + k) as u32;
        for set in out.attributes.polygon_sets.values_mut() {
            if set.contains(&(from as u32)) {
                set.insert(index);
            }
        }
    }
    homes
}

/// Give every polygon corner its UVs: rebuilt polygons in their own frame,
/// strips and end polygons by the seam rules.
fn carry_uvs(
    rebuilt: Rebuilt,
    out: &mut Mesh,
    strips: &[(u32, u32, usize, usize)],
    corners: &BTreeMap<u32, Vec<Corner>>,
    chamfer: bool,
) {
    let Rebuilt {
        mesh, defs, homes, ..
    } = rebuilt;
    let flat_at = |v: u32| {
        corners
            .get(&v)
            .is_some_and(|fan| crate::corner_uv::flat(mesh, fan.iter().map(|c| c.face)))
    };
    for (name, map) in out.uv_maps.iter_mut() {
        let rows_in = &mesh.uv_maps[name];
        let points = mesh.attributes.point_uvs.get(name);
        *map = out
            .faces
            .iter()
            .enumerate()
            .map(|(fi, face)| {
                face.vertices
                    .iter()
                    .map(|&id| match fi.checked_sub(mesh.faces.len()) {
                        // UVN-T-01 / UVN-B2-02: Edge Bevel's strip takes one
                        // side's frame on all its corners, its F2 side (the
                        // measured right neighbour). Edge Chamfer keeps the
                        // per-corner rule (its seam case is open). Measured
                        // on a flat grid and on a cube's edges (UVF-Q04).
                        Some(new) if new < strips.len() && !chamfer => {
                            let (x, y, f1, f2) = strips[new];
                            strip_uv(mesh, rows_in, defs, (x, y), f1, f2, id)
                                .or_else(|| uv_on(mesh, rows_in, defs, &homes[new], id))
                        }
                        Some(new) if new >= strips.len() && !chamfer => {
                            end_uv(mesh, rows_in, points, defs, corners, &flat_at, id)
                                .unwrap_or_else(|| uv_on(mesh, rows_in, defs, &homes[new], id))
                        }
                        Some(new) => uv_on(mesh, rows_in, defs, &homes[new], id),
                        None => uv_in(mesh, rows_in, defs, fi, id),
                    })
                    .collect()
            })
            .collect();
    }
    for (name, map) in out.attributes.uv_records.iter_mut() {
        *map = records_from_uvs(&out.faces, &out.uv_maps[name]);
    }
}

/// What the attribute passes read once the polygons are rebuilt.
#[derive(Clone, Copy)]
struct Rebuilt<'a> {
    mesh: &'a Mesh,
    /// How each new point was made.
    defs: &'a BTreeMap<u32, Def>,
    /// Per new polygon, the source polygons it lies on.
    homes: &'a [Vec<usize>],
    /// Per rebuilt polygon, the source corner each corner came from.
    from_corner: &'a BTreeMap<usize, Vec<usize>>,
}

// Corner weight and color maps and typed maps' corner values: a rebuilt
// polygon's corner takes its value where it lies in that polygon, a new
// polygon's corner its value in the source polygon it lies on (the
// first of its homes), interpolated as UVs are. A corner with no value
// of its own reads the point's value; a polygon made only from corners
// with no values of their own keeps none, so the point values still
// apply there.
#[allow(clippy::too_many_arguments)]
fn rows_of<T: CornerValue>(
    mesh: &Mesh,
    faces_out: &[Face],
    homes: &[Vec<usize>],
    defs: &BTreeMap<u32, Def>,
    rebuilt: &BTreeMap<usize, Vec<usize>>,
    source: &[Vec<Option<T>>],
    get: Lookup<T>,
    explicit: &dyn Fn(usize, usize) -> bool,
) -> Vec<Vec<Option<T>>> {
    let keeps_values = |fi: usize| {
        let from = match fi.checked_sub(mesh.faces.len()) {
            Some(new) => &homes[new][..],
            None => std::slice::from_ref(&fi),
        };
        from.iter()
            .any(|&f| (0..mesh.faces[f].vertices.len()).any(|c| explicit(f, c)))
    };
    faces_out
        .iter()
        .enumerate()
        .map(|(fi, face)| {
            let n = face.vertices.len();
            match fi.checked_sub(mesh.faces.len()) {
                None if !rebuilt.contains_key(&fi) => {
                    source.get(fi).cloned().unwrap_or_else(|| vec![None; n])
                }
                _ if !keeps_values(fi) => vec![None; n],
                None => face
                    .vertices
                    .iter()
                    .map(|&id| value_in(get, defs, fi, id))
                    .collect(),
                Some(new) => face
                    .vertices
                    .iter()
                    .map(|&id| value_on(get, mesh, defs, &homes[new], id))
                    .collect(),
            }
        })
        .collect()
}

/// Corner weight and color maps.
fn carry_corner_values(rebuilt: Rebuilt, out: &mut Mesh) {
    let Rebuilt {
        mesh,
        defs,
        homes,
        from_corner,
    } = rebuilt;
    let o = &mut out.attributes;
    let faces_out = &out.faces;
    let corner_of = |f: usize, v: u32| mesh.faces[f].vertices.iter().position(|&x| x == v);
    for (name, rows) in o.corner_weights.iter_mut() {
        let source = &mesh.attributes.corner_weights[name];
        let points = mesh.attributes.point_weights.get(name);
        let get = |f: usize, v: u32| -> Option<f64> {
            let corner = source.get(f)?.get(corner_of(f, v)?).copied().flatten();
            corner.or_else(|| points?.get(&v).copied())
        };
        let explicit = |f: usize, c: usize| {
            source
                .get(f)
                .and_then(|r| r.get(c))
                .is_some_and(Option::is_some)
        };
        *rows = rows_of(
            mesh,
            faces_out,
            homes,
            defs,
            from_corner,
            source,
            &get,
            &explicit,
        );
    }
    for (name, rows) in o.corner_colors.iter_mut() {
        let source = &mesh.attributes.corner_colors[name];
        let points = mesh.attributes.point_colors.get(name);
        let get = |f: usize, v: u32| -> Option<glam::DVec4> {
            let corner = source.get(f)?.get(corner_of(f, v)?).copied().flatten();
            corner.or_else(|| points?.get(&v).copied())
        };
        let explicit = |f: usize, c: usize| {
            source
                .get(f)
                .and_then(|r| r.get(c))
                .is_some_and(Option::is_some)
        };
        *rows = rows_of(
            mesh,
            faces_out,
            homes,
            defs,
            from_corner,
            source,
            &get,
            &explicit,
        );
    }
}

/// Typed maps' corner values.
fn carry_typed_corners(rebuilt: Rebuilt, out: &mut Mesh) {
    let Rebuilt {
        mesh,
        defs,
        homes,
        from_corner,
    } = rebuilt;
    let shape: Vec<usize> = out.faces.iter().map(|f| f.vertices.len()).collect();
    let o = &mut out.attributes;
    let faces_out = &out.faces;
    let corner_of = |f: usize, v: u32| mesh.faces[f].vertices.iter().position(|&x| x == v);
    for (name, map) in o.typed_maps.iter_mut() {
        if map.corners.is_empty() {
            continue;
        }
        let typed = &mesh.attributes.typed_maps[name];
        let explicit = |f: usize, c: usize| {
            typed
                .corners
                .get(f)
                .and_then(|r| r.get(c))
                .is_some_and(Option::is_some)
        };
        // Each component on its own, then put back together where every
        // component has a value.
        let dimension = typed.dimension as usize;
        if dimension == 0 {
            continue;
        }
        if matches!(
            typed.kind.as_str(),
            "normal3" | "tangent_basis6" | "position_derivative6"
        ) {
            // Directions don't blend: kept as vertex normal maps are.
            map.corners = shape
                .iter()
                .enumerate()
                .map(
                    |(fi, &n)| match (typed.corners.get(fi), from_corner.get(&fi)) {
                        (Some(old), Some(from)) => from.iter().map(|&c| old[c].clone()).collect(),
                        (Some(old), None) => old.clone(),
                        (None, _) => vec![None; n],
                    },
                )
                .collect();
            continue;
        }
        let parts: Vec<Vec<Vec<Option<f64>>>> = (0..dimension)
            .map(|k| {
                let source: Vec<Vec<Option<f64>>> = typed
                    .corners
                    .iter()
                    .map(|r| {
                        r.iter()
                            .map(|c| c.as_ref().and_then(|c| c.get(k).copied()))
                            .collect()
                    })
                    .collect();
                let get = |f: usize, v: u32| -> Option<f64> {
                    let c = corner_of(f, v)?;
                    typed.effective(mesh, f, c)?.get(k).copied()
                };
                rows_of(
                    mesh,
                    faces_out,
                    homes,
                    defs,
                    from_corner,
                    &source,
                    &get,
                    &explicit,
                )
            })
            .collect();
        map.corners = shape
            .iter()
            .enumerate()
            .map(|(fi, &n)| {
                if fi < mesh.faces.len() && !from_corner.contains_key(&fi) {
                    return typed
                        .corners
                        .get(fi)
                        .cloned()
                        .unwrap_or_else(|| vec![None; n]);
                }
                (0..n)
                    .map(|c| {
                        (0..dimension)
                            .map(|k| parts[k][fi][c])
                            .collect::<Option<Vec<f64>>>()
                    })
                    .collect()
            })
            .collect();
    }
}

// Vertex normal maps: a rebuilt polygon's corners keep the normal of the
// corner they came from; the new polygons' corners stay unassigned, as
// Add Loop leaves its new corners (provisional, EBC-Q13).
fn carry_corner_normals(rebuilt: Rebuilt, out: &mut Mesh) {
    let Rebuilt {
        mesh, from_corner, ..
    } = rebuilt;
    let shape: Vec<usize> = out.faces.iter().map(|f| f.vertices.len()).collect();
    let o = &mut out.attributes;
    for (name, rows) in o.corner_normals.iter_mut() {
        let source = &mesh.attributes.corner_normals[name];
        *rows = shape
            .iter()
            .enumerate()
            .map(|(fi, &n)| match (source.get(fi), from_corner.get(&fi)) {
                (Some(old), Some(from)) => from.iter().map(|&c| old[c]).collect(),
                (Some(old), None) => old.clone(),
                (None, _) => crate::NormalRow::absent(n),
            })
            .collect();
    }
}

// Point maps (weights, colors, morphs, UVs' point values and typed
// maps' point values): each new point takes the values of the points it
// was made from, blended the same way, so a weight map has no holes and
// a morph moves the new points with their neighbours.
fn carry_point_maps(rebuilt: Rebuilt, out: &mut Mesh) {
    let Rebuilt { mesh, defs, .. } = rebuilt;
    let o = &mut out.attributes;
    let (first, end) = (mesh.vertices.len() as u32, out.vertices.len() as u32);
    for (name, map) in o.point_weights.iter_mut() {
        map.extend(new_point_values(
            defs,
            first,
            end,
            &mesh.attributes.point_weights[name],
        ));
    }
    for (name, map) in o.point_colors.iter_mut() {
        map.extend(new_point_values(
            defs,
            first,
            end,
            &mesh.attributes.point_colors[name],
        ));
    }
    for (name, map) in o.relative_morphs.iter_mut() {
        map.extend(new_point_values(
            defs,
            first,
            end,
            &mesh.attributes.relative_morphs[name],
        ));
    }
    for (name, map) in o.point_uvs.iter_mut() {
        map.extend(new_point_values(
            defs,
            first,
            end,
            &mesh.attributes.point_uvs[name],
        ));
    }
    for (name, map) in o.typed_maps.iter_mut() {
        let typed = &mesh.attributes.typed_maps[name];
        let dimension = typed.dimension as usize;
        if typed.points.is_empty()
            || dimension == 0
            || matches!(
                typed.kind.as_str(),
                "normal3" | "tangent_basis6" | "position_derivative6"
            )
        {
            continue;
        }
        let parts: Vec<BTreeMap<u32, f64>> = (0..dimension)
            .map(|k| {
                let component: BTreeMap<u32, f64> = typed
                    .points
                    .iter()
                    .filter_map(|(&v, x)| Some((v, *x.get(k)?)))
                    .collect();
                new_point_values(defs, first, end, &component)
                    .into_iter()
                    .collect()
            })
            .collect();
        for id in first..end {
            if let Some(value) = parts.iter().map(|p| p.get(&id).copied()).collect() {
                map.points.insert(id, value);
            }
        }
    }
}

/// Carry every corner and point map onto the rebuilt mesh, and drop creases
/// whose edge is gone.
fn carry_maps(rebuilt: Rebuilt, out: &mut Mesh) {
    carry_corner_values(rebuilt, out);
    carry_typed_corners(rebuilt, out);
    carry_corner_normals(rebuilt, out);
    carry_point_maps(rebuilt, out);
    if !out.attributes.creases.is_empty() {
        let edges = out.edges();
        out.attributes
            .creases
            .retain(|c| edges.binary_search(&edge_key(c.a, c.b)).is_ok());
    }
}

/// How close two points must be for Auto Weld to merge them, per unit of
/// width (or of 1 for narrower bevels).
const WELD_TOLERANCE: f64 = 1e-9;

/// The same for Edge Bevel, per unit of width. Its width is held where points
/// meet (`edge_bevel_hold.rs`), and where they come together at a shallow
/// angle rounding leaves them further apart.
const MET_TOLERANCE: f64 = 1e-7;

/// The points Auto Weld may join: the new ones, and those at the far ends
/// of the edges they slid along.
fn weldable(
    mesh: &Mesh,
    out: &Mesh,
    on_edge: &BTreeMap<(u32, u32), u32>,
    touched: &BTreeSet<u32>,
    kept: &BTreeSet<u32>,
) -> Vec<u32> {
    on_edge
        .keys()
        .map(|&(_, s)| s)
        .filter(|s| !touched.contains(s) || kept.contains(s))
        .chain(mesh.vertices.len() as u32..out.vertices.len() as u32)
        .collect::<BTreeSet<u32>>()
        .into_iter()
        .collect()
}

/// Auto Weld: group the points of `near` that landed on another point (Stop
/// At Edge, coincident ends); the lower index survives.
fn weld_groups(out: &Mesh, mut near: Vec<u32>, width: f64, groups: &mut Vec<(Vec<u32>, DVec3)>) {
    let tolerance = WELD_TOLERANCE * width.max(1.);
    // Sorted by x, so each point is only compared with its neighbours
    // along x (a drag can make thousands of new points).
    let at = |v: u32| out.vertices[v as usize];
    near.sort_by(|&a, &b| at(a).x.total_cmp(&at(b).x));
    let mut grouped: BTreeSet<u32> = groups.iter().flat_map(|g| g.0.clone()).collect();
    for (i, &a) in near.iter().enumerate() {
        if grouped.contains(&a) {
            continue;
        }
        let pa = at(a);
        let mut members = vec![a];
        for &b in &near[i + 1..] {
            if at(b).x - pa.x > tolerance {
                break;
            }
            if !grouped.contains(&b) && at(b).distance(pa) <= tolerance {
                members.push(b);
            }
        }
        if members.len() > 1 {
            members.sort_unstable();
            grouped.extend(members.iter().copied());
            let position = at(members[0]);
            groups.push((members, position));
        }
    }
}

/// The same for Edge Bevel, whose small rounds closed to a point each before
/// this (`close_rounds`, in `groups`): one of those meets other points like
/// any single point does.
fn join_met(out: &Mesh, near: Vec<u32>, tolerance: f64, groups: &mut Vec<(Vec<u32>, DVec3)>) {
    let closed: BTreeSet<u32> = groups.iter().flat_map(|g| g.0.iter().copied()).collect();
    let single = |&v: &u32| (vec![v], out.vertices[v as usize]);
    groups.extend(near.iter().filter(|v| !closed.contains(v)).map(single));
    groups.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let mut joined: Vec<(Vec<u32>, DVec3)> = Vec::new();
    for (ids, at) in groups.drain(..) {
        let met = (joined.iter_mut().rev())
            .take_while(|(_, other)| at.x - other.x <= tolerance)
            .find(|(_, other)| other.distance(at) <= tolerance);
        match met {
            Some((have, _)) => {
                have.extend(ids);
                have.sort_unstable();
                have.dedup();
            }
            None => joined.push((ids, at)),
        }
    }
    joined.retain(|(ids, _)| ids.len() > 1);
    *groups = joined;
}

/// Every edge between two new points of the cleaned mesh.
fn edges_between_new(mesh_out: &Mesh, survivors: &[usize], first_new: usize) -> Vec<(u32, u32)> {
    let is_new: Vec<bool> = survivors.iter().map(|&old| old >= first_new).collect();
    // One pass over the corners (no whole-mesh edge map per drag frame).
    let mut between_new = BTreeSet::new();
    for f in &mesh_out.faces {
        let n = f.vertices.len();
        for i in 0..n {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % n]);
            if is_new[a as usize] && is_new[b as usize] {
                between_new.insert(edge_key(a, b));
            }
        }
    }
    between_new.into_iter().collect()
}

/// An opening with no area (Edge Chamfer's kept interior point, EBC-B3-06
/// and B3-07) can't be a polygon: its points join the new polygon across its
/// longest side instead. The reference keeps zero-area polygons there; this
/// is a deliberate departure, since Operandi refuses degenerate polygons.
fn flat_opening(
    out: &mut Mesh,
    ring: &[u32],
    new_faces: &mut [(Vec<u32>, Vec<usize>)],
    from_corner: &mut BTreeMap<usize, Vec<usize>>,
) -> bool {
    let n = ring.len();
    let q = |i: usize| out.vertices[ring[i % n] as usize];
    let mut normal = DVec3::ZERO;
    let mut perimeter = 0.;
    for i in 0..n {
        normal += q(i).cross(q(i + 1));
        perimeter += q(i).distance(q(i + 1));
    }
    if normal.length() > 1e-9 * perimeter * perimeter {
        return false;
    }
    let long = (0..n)
        .max_by(|&i, &j| q(i).distance(q(i + 1)).total_cmp(&q(j).distance(q(j + 1))))
        .unwrap_or(0);
    let (x, y) = (ring[long], ring[(long + 1) % n]);
    let corner = |face: &[u32]| {
        let m = face.len();
        (0..m).find(|&i| face[i] == y && face[(i + 1) % m] == x)
    };
    // y → (the rest of the ring) → x.
    let rest = (2..n).map(|k| ring[(long + k) % n]);
    for (face, _) in new_faces.iter_mut() {
        if let Some(i) = corner(face) {
            face.splice(i + 1..i + 1, rest);
            return true;
        }
    }
    // Else a rebuilt polygon beside the end; the added corners come from the
    // same source corner.
    for (&fi, sources) in from_corner.iter_mut() {
        let face = &mut out.faces[fi].vertices;
        if let Some(i) = corner(face) {
            face.splice(i + 1..i + 1, rest);
            sources.splice(i + 1..i + 1, vec![sources[i]; n - 2]);
            return true;
        }
    }
    false
}

/// The opening `ring` laid out as strip corners each followed by `n − 1`
/// profile rows, at least three strips: the ring turned to start at a
/// corner point, and each run of two or more corner points in a row (an
/// unselected edge between two strips adds one) with its index in that
/// turned ring. `None` for any other opening.
type Layout = (Vec<u32>, Vec<(usize, Vec<u32>)>);
fn corner_layout(ring: &[u32], n: usize, is_row: impl Fn(&u32) -> bool) -> Option<Layout> {
    let len = ring.len();
    // Start at a corner point that follows a row.
    let start = (0..len).find(|&i| !is_row(&ring[i]) && is_row(&ring[(i + len - 1) % len]))?;
    let mut turned = ring.to_vec();
    turned.rotate_left(start);
    let mut runs = Vec::new();
    let mut corners = 0;
    let mut i = 0;
    while i < len {
        let run: Vec<u32> = turned[i..]
            .iter()
            .take_while(|id| !is_row(id))
            .copied()
            .collect();
        if run.is_empty() {
            return None;
        }
        if run.len() > 1 {
            runs.push((i, run.clone()));
        }
        i += run.len();
        let rows = turned[i..].iter().take_while(|id| is_row(id)).count();
        if rows != n - 1 {
            return None;
        }
        i += rows;
        corners += 1;
    }
    (corners >= 3).then_some((turned, runs))
}

/// Corner Pattern None (the tester's Maya picture, 2026-11-24): fill a
/// four-sided opening (four strip corners, each side `n` segments: the
/// rounded outline and three strip ends) with an even `n` × `n` grid of
/// quads, a Coons patch of its four sides. Rows run from one side to the
/// opposite one, so a strip's rows wrap across the corner into the strip
/// opposite, and the lines between run straight up to the outline.
// The grid is indexed by row and line together.
#[allow(clippy::needless_range_loop)]
fn corner_grid(
    ring: &[u32],
    n: usize,
    out: &mut Mesh,
    defs: &mut BTreeMap<u32, Def>,
    new_faces: &mut Vec<(Vec<u32>, Vec<usize>)>,
    homes: &[usize],
) -> Result<()> {
    let len = ring.len();
    let at = |c: usize, t: usize| ring[(c * n + t) % len];
    // Sides in the opening's order: top 0 → 1, right 1 → 2, bottom 2 → 3,
    // left 3 → 0. Grid (i, j): i from the top side down, j left to right.
    let top = |j: usize| at(0, j);
    let right = |i: usize| at(1, i);
    let bottom = |j: usize| at(2, n - j);
    let left = |i: usize| at(3, n - i);
    let (c00, c0n, cn0, cnn) = (at(0, 0), at(1, 0), at(3, 0), at(2, 0));
    let mut grid = vec![vec![u32::MAX; n + 1]; n + 1];
    for i in 0..=n {
        for j in 0..=n {
            grid[i][j] = if i == 0 {
                top(j)
            } else if i == n {
                bottom(j)
            } else if j == 0 {
                left(i)
            } else if j == n {
                right(i)
            } else {
                let (s, t) = (j as f64 / n as f64, i as f64 / n as f64);
                let parts = [
                    (top(j), 1. - t),
                    (bottom(j), t),
                    (left(i), 1. - s),
                    (right(i), s),
                    (c00, -(1. - s) * (1. - t)),
                    (c0n, -s * (1. - t)),
                    (cn0, -(1. - s) * t),
                    (cnn, -s * t),
                ];
                let mut sum: BTreeMap<u32, f64> = BTreeMap::new();
                for (id, w) in parts {
                    *sum.entry(id).or_default() += w;
                }
                let comb: Comb = sum.into_iter().filter(|&(_, w)| w.abs() > 1e-15).collect();
                let position = comb
                    .iter()
                    .map(|&(id, w)| out.vertices[id as usize] * w)
                    .sum::<DVec3>();
                let id =
                    u32::try_from(out.vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
                out.vertices.push(position);
                defs.insert(id, Def::Blend(comb));
                id
            };
        }
    }
    // Wound as the opening runs: along the top (j up), down the right
    // (i up), back along the bottom, up the left.
    for i in 0..n {
        for j in 0..n {
            new_faces.push((
                vec![
                    grid[i][j],
                    grid[i][j + 1],
                    grid[i + 1][j + 1],
                    grid[i + 1][j],
                ],
                homes.to_vec(),
            ));
        }
    }
    Ok(())
}

/// Corner Pattern Radial and Uniform (the tester's Maya pictures,
/// 2026-11-24) where three strips of `n` rows meet: a grid with its pole at
/// one corner of the opening, `pole` (0, 1 or 2 strip corners along the
/// laid-out `ring`), on the corner's edge rather than inside it. Going out
/// from the pole, the two strips on either side of it (their profiles
/// pole→A and pole→B) give the grid's rows, which run across the corner
/// from one strip's row to the same row of the other; the third strip's
/// profile A→B is the far side, and its rows run as lines into the pole.
/// All quads, with thin triangles only at the pole.
/// * Radial: each row is shaped like the far profile, curved, so the rows
///   are rings around the pole.
/// * Uniform: each row is the far profile scaled in toward the pole, so
///   the rows nest as smooth arches and the lines close in on the pole
///   like a gothic arch (its sides widened by `uniform_bulge`).
/// * Pinch: each row is two straight runs meeting on the middle line, so
///   the rows are chevrons under a narrow spike.
// The grid is indexed by row and line together.
#[allow(clippy::needless_range_loop)]
#[allow(clippy::too_many_arguments)]
fn corner_fill(
    ring: &[u32],
    n: usize,
    pole: usize,
    wrap: bool,
    pattern: CornerPattern,
    out: &mut Mesh,
    defs: &mut BTreeMap<u32, Def>,
    new_faces: &mut Vec<(Vec<u32>, Vec<usize>)>,
    homes: &[usize],
) -> Result<()> {
    let len = ring.len();
    // Point `t` along the profile that starts at strip corner `c`.
    let at = |c: usize, t: usize| ring[(c * n + t) % len];
    let pole_id = at(pole, 0);
    // R: pole → A; O: the far profile from B (j = 0) to A (j = n); L: pole → B.
    let r = |i: usize| at(pole, i);
    let o = |j: usize| at(pole + 1, n - j);
    let l = |i: usize| at(pole + 2, n - i);
    let one = |id: u32, w: f64| (id, w);
    let add = |parts: Vec<(u32, f64)>| -> Comb {
        let mut sum: BTreeMap<u32, f64> = BTreeMap::new();
        for (id, w) in parts {
            *sum.entry(id).or_default() += w;
        }
        sum.into_iter().filter(|&(_, w)| w.abs() > 1e-15).collect()
    };
    // The Radial point at row i, line j: a blend of the two side profiles,
    // pushed out to land on the far profile at i = n.
    // Radial where one strip turns the other way (the tester's L, an inner
    // corner): every row wraps around the corner as an arc shaped like the
    // far profile; see `widen_sides`.
    // Uniform's arch bulges outward there: its sides go part of that way.
    // On an outer corner Uniform keeps its straight runs (its smooth
    // arches would be Radial's rows there).
    let inner = wrap;
    if wrap && pattern == CornerPattern::Uniform {
        widen_sides(ring, n, pole, out, uniform_bulge);
    }
    let wrap = wrap && pattern == CornerPattern::Radial && widen_sides(ring, n, pole, out, |_| 1.);
    let radial = |i: usize, s: f64, oj: Option<u32>| -> Comb {
        let f = if wrap { 1. } else { i as f64 / n as f64 };
        let mut parts = vec![one(l(i), 1. - s), one(r(i), s)];
        parts.push(one(l(n), -f * (1. - s)));
        parts.push(one(r(n), -f * s));
        match oj {
            Some(id) => parts.push(one(id, f)),
            // Between two far points (the middle line of an odd n).
            None => {
                let k = s * n as f64;
                let (j0, w) = (k.floor() as usize, k.fract());
                parts.push(one(o(j0), f * (1. - w)));
                parts.push(one(o((j0 + 1).min(n)), f * w));
            }
        }
        add(parts)
    };
    let mut grid = vec![vec![u32::MAX; n + 1]; n + 1];
    for i in 0..=n {
        for j in 0..=n {
            grid[i][j] = if i == 0 {
                pole_id
            } else if i == n {
                o(j)
            } else if j == 0 {
                l(i)
            } else if j == n {
                r(i)
            } else {
                let s = j as f64 / n as f64;
                // Uniform (the tester's Maya picture, 2026-11-25: "should
                // look smoother"): each row is the far profile's arch,
                // scaled in toward the pole, so the rows nest as smooth
                // arches and the lines bend gradually into the pole.
                // Pinch keeps the straight runs to the middle line, and so
                // does Uniform on an outer corner.
                let comb = if pattern == CornerPattern::Pinch
                    || (pattern == CornerPattern::Uniform && !inner)
                {
                    // Straight from the side row to the middle line.
                    let mid = radial(i, 0.5, None);
                    let (side, t) = if s <= 0.5 {
                        (l(i), 2. * s)
                    } else {
                        (r(i), 2. * (1. - s))
                    };
                    let mut parts: Vec<(u32, f64)> = vec![one(side, 1. - t)];
                    parts.extend(mid.into_iter().map(|(id, w)| (id, w * t)));
                    add(parts)
                } else {
                    radial(i, s, Some(o(j)))
                };
                let position = comb
                    .iter()
                    .map(|&(id, w)| out.vertices[id as usize] * w)
                    .sum::<DVec3>();
                let id =
                    u32::try_from(out.vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
                out.vertices.push(position);
                defs.insert(id, Def::Blend(comb));
                id
            };
        }
    }
    // Wound as the opening runs: pole → A along j = n, A → B along i = n,
    // B → pole along j = 0.
    // On an inner corner Radial's first arc closes on the pole as one
    // polygon, as in Maya (the tester's picture, 2026-11-24), not a fan.
    if wrap {
        let mut top = vec![pole_id];
        top.extend((0..=n).rev().map(|j| grid[1][j]));
        new_faces.push((top, homes.to_vec()));
    }
    for i in 0..n {
        for j in 0..n {
            if wrap && i == 0 {
                continue;
            }
            let face = if i == 0 {
                vec![pole_id, grid[1][j + 1], grid[1][j]]
            } else {
                vec![
                    grid[i][j],
                    grid[i][j + 1],
                    grid[i + 1][j + 1],
                    grid[i + 1][j],
                ]
            };
            new_faces.push((face, homes.to_vec()));
        }
    }
    Ok(())
}

/// Uniform's arch (the tester's Maya picture, 2026-11-25): how far its
/// sides go toward the wrapped ones at fraction `t` from the pole (0) to
/// the far strip (1). Fuller near the strip, narrowing to the point, a
/// gothic arch whose sides run on out of the strip without a bend.
fn uniform_bulge(t: f64) -> f64 {
    t.sqrt()
}

/// An inner corner's sides (the tester's L and Maya's Radial and Patch
/// pictures, 2026-11-24): where one strip turns the other way, the rows of
/// the two side strips (pole → B and pole → A) don't stop on a mitre line
/// but wrap around the corner as arcs shaped like the far profile (the
/// turning strip's end), only the top line staying sharp at the pole. Each
/// side row's end slides back along its strip so that row i is the far
/// profile moved by one offset T(i), which differs from the side rows' ends
/// only along their strips. Returns false (nothing moved) if that can't be
/// solved.
fn widen_sides(
    ring: &[u32],
    n: usize,
    pole: usize,
    out: &mut Mesh,
    amount: impl Fn(f64) -> f64,
) -> bool {
    if n < 2 {
        return false;
    }
    let len = ring.len();
    let at = |c: usize, t: usize| ring[(c * n + t) % len];
    let r = |i: usize| at(pole, i);
    let o = |j: usize| at(pole + 1, n - j);
    let l = |i: usize| at(pole + 2, n - i);
    let q = |id: u32| out.vertices[id as usize];
    // The strips' directions: the far profile's tangents at its ends.
    let tangent = |a: u32, b: u32, c: u32| (q(b) * 4. - q(a) * 3. - q(c)).try_normalize();
    let (Some(dl), Some(dr)) = (tangent(o(0), o(1), o(2)), tangent(o(n), o(n - 1), o(n - 2)))
    else {
        return false;
    };
    let mut moved = Vec::new();
    for i in 1..n {
        let (ul, ur) = (q(l(i)) - q(l(n)), q(r(i)) - q(r(n)));
        // ul + a·dl = ur + b·dr, least squares.
        let d = ur - ul;
        let (aa, ab, bb) = (dl.dot(dl), -dl.dot(dr), dr.dot(dr));
        let det = aa * bb - ab * ab;
        if det.abs() < 1e-12 {
            return false;
        }
        let (x, y) = (dl.dot(d), -dr.dot(d));
        let t = ul + dl * ((x * bb - y * ab) / det);
        let (pl, pr) = (q(l(i)), q(r(i)));
        let amount = amount(i as f64 / n as f64);
        moved.push((
            l(i),
            pl + (q(o(0)) + t - pl) * amount,
            r(i),
            pr + (q(o(n)) + t - pr) * amount,
        ));
    }
    for (a, pa, b, pb) in moved {
        out.vertices[a as usize] = pa;
        out.vertices[b as usize] = pb;
    }
    true
}

/// Patch on an inner corner whose sides `widen_sides` moved (even `n`; the
/// tester's Maya Patch picture, 2026-11-24): the measured three-sector
/// layout (each strip corner an m × m grid, m = n / 2, the three meeting at
/// one centre), but every point lies on the same wrapped surface as Radial,
/// so the side strips' rows run on into the corner as curves and cross near
/// the pole instead of meeting straight-sided panels. A point is placed by
/// its share of the pole (how far down the rows it lies) and the shares of
/// the two far corners (where across the rows).
#[allow(clippy::too_many_arguments)]
fn corner_patch_wrapped(
    ring: &[u32],
    n: usize,
    pole: usize,
    out: &mut Mesh,
    defs: &mut BTreeMap<u32, Def>,
    new_faces: &mut Vec<(Vec<u32>, Vec<usize>)>,
    homes: &[usize],
) -> Result<()> {
    let len = ring.len();
    let at = |c: usize, t: usize| ring[(c * n + t) % len];
    let pole_id = at(pole, 0);
    let r = |i: usize| at(pole, i);
    let o = |j: usize| at(pole + 1, n - j);
    let l = |i: usize| at(pole + 2, n - i);
    let m = n / 2;
    let nf = n as f64;
    // A point on ring i (1..=n) at a fraction across (0 at L, 1 at R): the
    // far profile moved by the ring's offset, as a blend of ring points.
    let on_ring = |i: usize, across: f64| -> Comb {
        let k = across * nf;
        let j0 = (k.floor().max(0.) as usize).min(n - 1);
        let w = k - j0 as f64;
        // Each side's offset from the far profile, blended across, so the
        // ring ends exactly on both sides however far each moved.
        vec![
            (l(i), 1. - across),
            (o(0), -(1. - across)),
            (r(i), across),
            (o(n), -across),
            (o(j0), 1. - w),
            (o(j0 + 1), w),
        ]
    };
    // The wrapped surface at `down` rows from the pole (0..=n) and a
    // fraction `across` (0 at L, 1 at R).
    let comb_at = |down: f64, across: f64| -> Comb {
        let i0 = (down.floor().max(0.) as usize).min(n - 1);
        let w = down - i0 as f64;
        let ring_at = |i: usize| -> Comb {
            if i == 0 {
                vec![(pole_id, 1.)]
            } else {
                on_ring(i, across)
            }
        };
        let mut sum: BTreeMap<u32, f64> = BTreeMap::new();
        for (id, x) in ring_at(i0) {
            *sum.entry(id).or_default() += x * (1. - w);
        }
        for (id, x) in ring_at(i0 + 1) {
            *sum.entry(id).or_default() += x * w;
        }
        sum.into_iter().filter(|&(_, x)| x.abs() > 1e-15).collect()
    };
    // Shares: [pole, L's far corner, R's far corner].
    let comb_of = |b: [f64; 3]| -> Comb {
        let side = b[1] + b[2];
        let across = if side < 1e-12 { 0.5 } else { b[2] / side };
        comb_at((1. - b[0]) * nf, across)
    };
    let key = |b: [f64; 3]| b.map(|x| (x * 1e9).round() as i64);
    // Points on the opening (one share zero) are the ring's own.
    let on_opening = |b: [f64; 3]| -> Option<u32> {
        let step = |x: f64| (x * nf).round() as usize;
        if b[2].abs() < 1e-9 {
            Some(l(step(b[1])))
        } else if b[1].abs() < 1e-9 {
            Some(r(step(b[2])))
        } else if b[0].abs() < 1e-9 {
            Some(o(step(b[2])))
        } else {
            None
        }
    };
    let mut made: BTreeMap<[i64; 3], u32> = BTreeMap::new();
    // Each inside point's sector and place in it, for laying it out below.
    let mut cell: BTreeMap<u32, (usize, usize, usize)> = BTreeMap::new();
    for c in 0..3 {
        let (a, b) = ((c + 1) % 3, (c + 2) % 3);
        let mut corner = [0f64; 3];
        corner[c] = 1.;
        let mid = |x: usize| {
            let mut t = [0f64; 3];
            t[c] = 0.5;
            t[x] = 0.5;
            t
        };
        let (ma, mb, centre) = (mid(a), mid(b), [1. / 3.; 3]);
        // Sector at corner c: bilinear over c, mid(c, a), centre, mid(c, b).
        let point = |u: usize, v: usize| -> [f64; 3] {
            let (fu, fv) = (u as f64 / m as f64, v as f64 / m as f64);
            let mut w = [0f64; 3];
            for k in 0..3 {
                w[k] = corner[k] * (1. - fu) * (1. - fv)
                    + ma[k] * fu * (1. - fv)
                    + centre[k] * fu * fv
                    + mb[k] * (1. - fu) * fv;
            }
            w
        };
        for u in 0..m {
            for v in 0..m {
                let quad = [
                    point(u, v),
                    point(u + 1, v),
                    point(u + 1, v + 1),
                    point(u, v + 1),
                ];
                // Counter-clockwise in (share of R, 1 - share of pole), as
                // the pole grid's faces run.
                let xy = |b: [f64; 3]| (b[2], b[1] + b[2]);
                let mut area = 0.;
                for k in 0..4 {
                    let (p0, p1) = (xy(quad[k]), xy(quad[(k + 1) % 4]));
                    area += p0.0 * p1.1 - p1.0 * p0.1;
                }
                let mut face = Vec::with_capacity(4);
                let places = [(u, v), (u + 1, v), (u + 1, v + 1), (u, v + 1)];
                for (bary, (pu, pv)) in quad.into_iter().zip(places) {
                    let id = if let Some(id) = on_opening(bary) {
                        id
                    } else if let Some(&id) = made.get(&key(bary)) {
                        id
                    } else {
                        let comb = comb_of(bary);
                        let position = comb
                            .iter()
                            .map(|&(id, w)| out.vertices[id as usize] * w)
                            .sum::<DVec3>();
                        let id = u32::try_from(out.vertices.len())
                            .map_err(|_| "Mesh point budget exceeded")?;
                        out.vertices.push(position);
                        defs.insert(id, Def::Blend(comb));
                        made.insert(key(bary), id);
                        cell.insert(id, (c, pu, pv));
                        id
                    };
                    face.push(id);
                }
                if area < 0. {
                    face.reverse();
                }
                new_faces.push((face, homes.to_vec()));
            }
        }
    }
    // Lay each sector out as Maya's Patch does (the tester's pictures: the
    // grid lines turn like nested L's from one strip into the next, every
    // polygon inside that L): a Coons grid between the sector's real sides
    // (two runs of the opening and two straight lines to the centre), each
    // point then set onto the wrapped surface. (Spacing points by their
    // share of the pole bent every line toward it, a Pinch look.)
    let place = |c: &Comb, out: &Mesh| {
        c.iter()
            .map(|&(id, w)| out.vertices[id as usize] * w)
            .sum::<DVec3>()
    };
    let steps = 48usize;
    let mut samples: Vec<(f64, f64, DVec3)> = Vec::with_capacity((steps + 1) * (steps + 1));
    for a in 0..=steps {
        for b in 0..=steps {
            let (down, across) = (a as f64 / steps as f64 * nf, b as f64 / steps as f64);
            samples.push((down, across, place(&comb_at(down, across), out)));
        }
    }
    let onto = |target: DVec3, out: &Mesh| -> (f64, f64) {
        let mut best = samples
            .iter()
            .min_by(|x, y| {
                x.2.distance_squared(target)
                    .total_cmp(&y.2.distance_squared(target))
            })
            .map_or((0., 0.5), |s| (s.0, s.1));
        let mut step = (nf / steps as f64, 1. / steps as f64);
        for _ in 0..8 {
            step = (step.0 * 0.5, step.1 * 0.5);
            let mut pick = best;
            let mut d = place(&comb_at(best.0, best.1), out).distance_squared(target);
            for (da, db) in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)] {
                let c = (
                    (best.0 + da * step.0).clamp(0., nf),
                    (best.1 + db * step.1).clamp(0., 1.),
                );
                let e = place(&comb_at(c.0, c.1), out).distance_squared(target);
                if e < d {
                    (pick, d) = (c, e);
                }
            }
            best = pick;
        }
        best
    };
    let pos = |id: u32, out: &Mesh| out.vertices[id as usize];
    let corner_id = [pole_id, o(0), o(n)];
    // The opening's point `t` (0..=m) from corner c toward corner x.
    let side = |c: usize, x: usize, t: usize| -> u32 {
        let mut b = [0f64; 3];
        b[c] = 1. - t as f64 / n as f64;
        b[x] = t as f64 / n as f64;
        on_opening(b).unwrap_or(corner_id[c])
    };
    let centre_id = made.get(&key([1. / 3.; 3])).copied();
    let centre = {
        let mean =
            (pos(side(0, 1, m), out) + pos(side(1, 2, m), out) + pos(side(2, 0, m), out)) / 3.;
        let (down, across) = onto(mean, out);
        place(&comb_at(down, across), out)
    };
    let mut laid: Vec<(u32, Comb)> = Vec::new();
    for (&id, &(c, u, v)) in &cell {
        let (a, b) = ((c + 1) % 3, (c + 2) % 3);
        let (fs, ft) = (u as f64 / m as f64, v as f64 / m as f64);
        let cp = pos(corner_id[c], out);
        let (ma, mb) = (pos(side(c, a, m), out), pos(side(c, b, m), out));
        let along_a = |t: usize| pos(side(c, a, t), out);
        let along_b = |t: usize| pos(side(c, b, t), out);
        let target = if Some(id) == centre_id {
            centre
        } else {
            (1. - ft) * along_a(u)
                + ft * mb.lerp(centre, fs)
                + (1. - fs) * along_b(v)
                + fs * ma.lerp(centre, ft)
                - ((1. - fs) * (1. - ft) * cp
                    + fs * (1. - ft) * ma
                    + fs * ft * centre
                    + (1. - fs) * ft * mb)
        };
        let (down, across) = onto(target, out);
        laid.push((id, comb_at(down, across)));
    }
    for (id, comb) in laid {
        out.vertices[id as usize] = place(&comb, out);
        defs.insert(id, Def::Blend(comb));
    }
    Ok(())
}

/// How far to the wrong side of a strip's edge an unselected edge must lead
/// (as the sine of the angle between them) for a point on it to fold the
/// strip. Exactly in line leaves the strip no width, but folds nothing, and
/// stays as it is (EBF-05).
const LEAST_FOLD: f64 = 1e-6;

/// How far (as the sine of the angle between its two sides) an edge must
/// fold to count as bending out or in.
const LEAST_BEND: f64 = 1e-3;

/// Whether the measured surface was checked for the corner at `v` where the
/// `n`-row strip ends in `ring` meet: three or more strips that all bend out
/// or all bend in, alone or with strips lying flat in a face (EBK-16), or a
/// cross of four on a flat surface (three in a T don't fit, EBK-18).
fn bends_are_measured(facts: &Strips, build: &Build, v: u32, ring: &[u32], n: usize) -> bool {
    let strips = ring.len() / n;
    let (mut out, mut inward) = (0, 0);
    for i in 0..strips {
        let ends = (ring[i * n], ring[(i + 1) * n % ring.len()]);
        // Only this point's strips: a selection can hold thousands.
        let strip = facts.corners[&v].iter().find_map(|c| {
            let (x, y) = edge_key(v, c.next);
            let run = build.ends.get(&(x, y, v))?;
            let run = (run[0], run[run.len() - 1]);
            (run == ends || run == (ends.1, ends.0)).then_some((x, y))
        });
        let Some(edge) = strip else {
            return false;
        };
        match facts.bend(edge) {
            b if b > LEAST_BEND => out += 1,
            b if b < -LEAST_BEND => inward += 1,
            _ => {}
        }
    }
    match (out, inward) {
        (0, 0) => strips == 4,
        (bent, 0) | (0, bent) => bent >= 3,
        _ => false,
    }
}

/// Where a [`corner_patch`]'s grids meet.
#[derive(Clone, Copy, PartialEq)]
enum PatchCenter {
    /// Square and Sharp keep the corner sharp: at the original point (Depth
    /// ignored, EBS-03).
    Kept(u32),
    /// On straight lines from the strip ends: corners the measured surface
    /// wasn't checked for.
    Straight,
    /// On the measured surface (EBK-10..13).
    Smooth,
}

impl PatchCenter {
    fn straight(facts: &Strips, v: u32) -> Self {
        if facts.shape.square {
            Self::Kept(v)
        } else {
            Self::Straight
        }
    }

    /// Smooth for Round strips without a picked profile, in Edge Chamfer and
    /// in Edge Bevel's Default and Patch, where the measured rule holds
    /// ([`bends_are_measured`]).
    fn of(facts: &Strips, v: u32, ring: &[u32], n: usize, build: &Build) -> Self {
        let shape = &facts.shape;
        let measured = shape.chamfer
            || matches!(
                facts.settings.options.corner,
                CornerPattern::Balanced | CornerPattern::Patch
            );
        if !shape.square
            && shape.shaped.is_none()
            && shape.laid.is_none()
            && measured
            && bends_are_measured(facts, build, v, ring, n)
        {
            Self::Smooth
        } else {
            Self::straight(facts, v)
        }
    }
}

/// EBC-J-05 / EBC-B3-04: fill the opening `ring` where strips of `n` rows
/// meet (`ring[0]`, `ring[n]`, … are strip corners, the rest profile rows,
/// wound against the polygons around it). Each corner gets an m × m grid of
/// quads (m = n / 2) bounded by its two half-profiles; with even `n` the
/// grids share one centre point, with odd `n` strips of quads run along each
/// profile's middle segment to a central polygon. This reproduces the
/// measured face layouts for 2, 3, 4 and 6 rows at three edges.
///
/// Positions: [`CornerSurface`] where `center` is Smooth. Elsewhere
/// (provisional, EBC-Q08) with even rows the grids' shared far
/// corner is the mean of the parallelograms A + B − C of each corner C and
/// the two profile points A, B m rows away (this gives the measured centre,
/// 2·mean(middle rows) − mean(corners)); with odd rows the central
/// polygon's corners sit 1/n of the way from that mean toward each corner.
/// Each grid's far sides are straight and its inside is a Coons patch. The
/// measured inner points of 3+ rows differ from these by up to about 0.1 of
/// the width.
// The grids are indexed by region, column and row together.
#[allow(clippy::needless_range_loop)]
#[allow(clippy::too_many_arguments)]
fn corner_patch(
    ring: &[u32],
    n: usize,
    center: PatchCenter,
    out: &mut Mesh,
    defs: &mut BTreeMap<u32, Def>,
    new_faces: &mut Vec<(Vec<u32>, Vec<usize>)>,
    homes: &[usize],
) -> Result<()> {
    let len = ring.len();
    let k = len / n;
    let m = n / 2;
    let odd = n % 2 == 1;
    let r = |i: isize| ring[i.rem_euclid(len as isize) as usize];
    let scale = |c: &Comb, w: f64| -> Comb { c.iter().map(|&(id, x)| (id, x * w)).collect() };
    let add = |parts: &[Comb]| -> Comb {
        let mut sum: BTreeMap<u32, f64> = BTreeMap::new();
        for part in parts {
            for &(id, w) in part {
                *sum.entry(id).or_default() += w;
            }
        }
        sum.into_iter().filter(|&(_, w)| w != 0.).collect()
    };
    let lerp_comb = |a: &Comb, b: &Comb, t: f64| add(&[scale(a, 1. - t), scale(b, t)]);
    let mut make = |out: &mut Mesh, comb: Comb| -> Result<u32> {
        let position = comb
            .iter()
            .map(|&(id, w)| out.vertices[id as usize] * w)
            .sum::<DVec3>();
        let id = u32::try_from(out.vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
        out.vertices.push(position);
        defs.insert(id, Def::Blend(comb));
        Ok(id)
    };
    let one = |id: u32| -> Comb { vec![(id, 1.)] };
    // Per region: its corner C, the profile points A(j) forward and B(j)
    // backward in the ring, and the far corner P.
    let a = |i: usize, j: usize| r((i * n + j) as isize);
    let b = |i: usize, j: usize| r(i as isize * n as isize - j as isize);
    let far: Vec<Comb> = (0..k)
        .map(|i| add(&[one(a(i, m)), one(b(i, m)), scale(&one(a(i, 0)), -1.)]))
        .collect();
    let mean = add(&far
        .iter()
        .map(|c| scale(c, 1. / k as f64))
        .collect::<Vec<_>>());
    let far: Vec<Comb> = if odd {
        // The central polygon: the corners' shape, 1/n the size, around
        // that mean (the parallelograms themselves coincide on a flat
        // patch, e.g. EBC-B3-07's planar T).
        (0..k)
            .map(|i| lerp_comb(&mean, &one(a(i, 0)), 1. / n as f64))
            .collect()
    } else if let PatchCenter::Kept(v) = center {
        vec![one(v); k]
    } else {
        vec![mean; k]
    };
    let mut grid = vec![vec![vec![u32::MAX; m + 1]; m + 1]; k];
    let middle = match center {
        PatchCenter::Kept(v) => Some(v),
        _ if odd => None,
        _ => Some(make(out, far[0].clone())?),
    };
    for i in 0..k {
        for j in 0..=m {
            grid[i][j][0] = a(i, j);
            grid[i][0][j] = b(i, j);
        }
        grid[i][m][m] = match middle {
            Some(c) => c,
            None => make(out, far[i].clone())?,
        };
    }
    // Far sides: A(m) → P (j = m) and B(m) → P (row m). With even rows a
    // region's A side is the next region's B side.
    for i in 0..k {
        for t in 1..m {
            let s = t as f64 / m as f64;
            grid[i][m][t] = make(out, lerp_comb(&one(a(i, m)), &far[i], s))?;
        }
    }
    for i in 0..k {
        for t in 1..m {
            grid[i][t][m] = if odd {
                let s = t as f64 / m as f64;
                make(out, lerp_comb(&one(b(i, m)), &far[i], s))?
            } else {
                grid[(i + k - 1) % k][m][t]
            };
        }
    }
    // Inside: a Coons patch over the four sides.
    for i in 0..k {
        let c = one(a(i, 0));
        for j in 1..m {
            for t in 1..m {
                let (u, v) = (j as f64 / m as f64, t as f64 / m as f64);
                let bottom = one(a(i, j));
                let left = one(b(i, t));
                let top = lerp_comb(&one(b(i, m)), &far[i], u);
                let right = lerp_comb(&one(a(i, m)), &far[i], v);
                let comb = add(&[
                    scale(&bottom, 1. - v),
                    scale(&top, v),
                    scale(&left, 1. - u),
                    scale(&right, u),
                    scale(&c, -(1. - u) * (1. - v)),
                    scale(&one(a(i, m)), -u * (1. - v)),
                    scale(&one(b(i, m)), -(1. - u) * v),
                    scale(&far[i], -u * v),
                ]);
                grid[i][j][t] = make(out, comb)?;
            }
        }
    }
    if center == PatchCenter::Smooth {
        smooth_patch(ring, n, &grid, out, defs);
    }
    for g in &grid {
        for j in 0..m {
            for t in 0..m {
                new_faces.push((
                    vec![g[j][t + 1], g[j][t], g[j + 1][t], g[j + 1][t + 1]],
                    homes.to_vec(),
                ));
            }
        }
    }
    if odd {
        for i in 0..k {
            let (g, h) = (&grid[i], &grid[(i + 1) % k]);
            for t in 0..m {
                new_faces.push((
                    vec![g[m][t + 1], g[m][t], h[t][m], h[t + 1][m]],
                    homes.to_vec(),
                ));
            }
        }
        new_faces.push(((0..k).map(|i| grid[i][m][m]).collect(), homes.to_vec()));
    }
    Ok(())
}

/// Set the inside points of a [`corner_patch`]'s grids onto the measured
/// surface (EBK-10..13).
fn smooth_patch(
    ring: &[u32],
    n: usize,
    grids: &[Vec<Vec<u32>>],
    out: &mut Mesh,
    defs: &mut BTreeMap<u32, Def>,
) {
    let Some(surface) = CornerSurface::new(ring, n, |id| out.vertices[id as usize]) else {
        return;
    };
    for (corner, grid) in grids.iter().enumerate() {
        // Row and column 0 are the rim's own points.
        for (j, row) in grid.iter().enumerate().skip(1) {
            for (t, &id) in row.iter().enumerate().skip(1) {
                let comb = surface.point(corner, j, t);
                let position = comb
                    .iter()
                    .map(|&(id, w)| out.vertices[id as usize] * w)
                    .sum::<DVec3>();
                out.vertices[id as usize] = position;
                defs.insert(id, Def::Blend(comb));
            }
        }
    }
}
