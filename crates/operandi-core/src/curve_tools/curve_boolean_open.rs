//! Curve Boolean with an open straight curve on one side or both
//! (booleans/BOOLEAN-TYPES.md section 5, BTY-30..32, 34 and 60..76): a
//! closed curve ("square") and an open one ("line"), or two open ones.
//! `curve_boolean.rs` has two closed curves.
//!
//! Both curves get a point at every crossing. The line's parts between them
//! lie inside or outside the square, and the operation picks from those and
//! the square itself; the square is never split. What isn't measured is
//! refused: smooth curves, Clip, sides that run along each other, and most of
//! Trim with Merge Curves.
use crate::curve_boolean::{CurveBooleanOp, CurveBooleanOptions, inside};
use crate::{CurveKind, Mesh, PolygonRepresentation, Result};
use glam::{DVec2, DVec3};

/// Two points this close are the same, as a share of the curves' size.
const NEAR_SHARE: f64 = 1e-9;
/// How far a flat curve's points may be off its plane, likewise.
const FLAT_SHARE: f64 = 1e-6;
/// Below this sine two sides count as parallel.
const PARALLEL: f64 = 1e-9;

/// Two places on a curve this close are the same, as a share of a side.
const SAME_PLACE: f64 = 1e-7;

/// The plane the curves are cut in.
pub(crate) struct Plane {
    u: DVec3,
    v: DVec3,
    /// Auto (BTY-72): every new curve is moved into the plane through this
    /// point.
    flatten: Option<DVec3>,
}

impl Plane {
    fn flat(&self, p: DVec3) -> DVec2 {
        DVec2::new(p.dot(self.u), p.dot(self.v))
    }
    fn place(&self, p: DVec3) -> DVec3 {
        let Some(origin) = self.flatten else {
            return p;
        };
        let normal = self.u.cross(self.v);
        p - normal * (p - origin).dot(normal)
    }
}

/// One curve taking part.
struct Path {
    face: usize,
    closed: bool,
    p3: Vec<DVec3>,
    p2: Vec<DVec2>,
}

impl Path {
    fn sides(&self) -> usize {
        self.p2.len() - usize::from(!self.closed)
    }
    fn side(&self, i: usize) -> (DVec2, DVec2) {
        (self.p2[i], self.p2[(i + 1) % self.p2.len()])
    }
    /// The height-true point at `at`: a side's number plus how far along it.
    fn point(&self, at: f64) -> DVec3 {
        let i = (at as usize).min(self.sides() - 1);
        self.p3[i].lerp(self.p3[(i + 1) % self.p3.len()], at - i as f64)
    }
    fn at_end(&self, at: f64) -> bool {
        !self.closed && (at == 0. || at == self.sides() as f64)
    }
}

/// A place where the two curves meet.
#[derive(Clone, Copy)]
struct Crossing {
    /// Where on the selected curve and on the other one.
    at: [f64; 2],
    p: DVec3,
}

/// A new curve.
pub(crate) struct NewCurve {
    pub(crate) points: Vec<DVec3>,
    pub(crate) closed: bool,
    /// The curve it takes its material from (BTY-63).
    pub(crate) face: usize,
}

/// What the new curves share points at (BTY-62).
pub(crate) struct Made {
    pub(crate) curves: Vec<NewCurve>,
    pub(crate) shared: Vec<DVec3>,
    pub(crate) near: f64,
}

pub(crate) fn is_open_curve(mesh: &Mesh, f: usize) -> bool {
    matches!(
        mesh.attributes.representations.get(f),
        Some(PolygonRepresentation::Polyline { closed: false, .. })
    ) && mesh.faces[f].vertices.len() >= 2
}

fn is_straight(mesh: &Mesh, f: usize) -> bool {
    matches!(
        mesh.attributes.representations.get(f),
        Some(PolygonRepresentation::Polyline {
            curve: CurveKind::Line,
            ..
        })
    )
}

fn points_of(mesh: &Mesh, f: usize) -> Vec<DVec3> {
    let vertices = &mesh.faces[f].vertices;
    vertices
        .iter()
        .map(|&v| mesh.vertices[v as usize])
        .collect()
}

fn size_of(points: &[DVec3]) -> f64 {
    let (lo, hi) = points
        .iter()
        .fold((DVec3::MAX, DVec3::MIN), |(l, h), &p| (l.min(p), h.max(p)));
    (hi - lo).length()
}

/// The normal of the plane `points` lie in, however they run: `None` when
/// they lie on one straight line, an error when they aren't flat.
fn normal_of(points: &[DVec3], size: f64) -> Result<Option<DVec3>> {
    let first = points[0];
    let far = |p: &DVec3| p.distance_squared(first);
    let Some(&b) = points.iter().max_by(|a, b| far(a).total_cmp(&far(b))) else {
        return Ok(None);
    };
    let along = (b - first).normalize_or_zero();
    let off = |p: &DVec3| (p - first) - along * (p - first).dot(along);
    let widest = (points.iter().map(off))
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .unwrap_or_default();
    if widest.length() <= FLAT_SHARE * size {
        return Ok(None);
    }
    let normal = along.cross(widest).normalize();
    if (points.iter()).any(|&p| (p - first).dot(normal).abs() > FLAT_SHARE * size) {
        return refuse("Auto needs flat curves here. Set Axis to X, Y or Z");
    }
    Ok(Some(normal))
}

/// BTY-70/72: the plane for `axis` (0 Auto, 1 X, 2 Y, 3 Z). `curves` starts
/// with the selected one; Auto needs them all flat, and all the same way.
fn plane(curves: &[Vec<DVec3>], axis: u8, size: f64) -> Result<Plane> {
    let square_to = |normal: DVec3, flatten| {
        let (u, v) = normal.any_orthonormal_pair();
        Plane { u, v, flatten }
    };
    match axis {
        1 => return Ok(square_to(DVec3::X, None)),
        2 => return Ok(square_to(DVec3::Y, None)),
        3 => return Ok(square_to(DVec3::Z, None)),
        _ => {}
    }
    // One straight line has no plane of its own: the first curve that has
    // one, else the one all the lines lie in.
    let mut normal = None;
    for curve in curves {
        normal = normal.or(normal_of(curve, size)?);
    }
    if normal.is_none() {
        normal = normal_of(&curves.concat(), size)?;
    }
    let level = |curve: &Vec<DVec3>, normal: DVec3| {
        (curve.iter()).all(|&p| (p - curve[0]).dot(normal).abs() <= FLAT_SHARE * size)
    };
    match normal {
        Some(n) if curves.iter().all(|c| level(c, n)) => Ok(square_to(n, Some(curves[0][0]))),
        _ => refuse("Auto finds no plane these curves lie in. Set Axis to X, Y or Z"),
    }
}

fn path(mesh: &Mesh, f: usize, plane: &Plane) -> Path {
    let p3 = points_of(mesh, f);
    Path {
        face: f,
        closed: !is_open_curve(mesh, f),
        p2: p3.iter().map(|&p| plane.flat(p)).collect(),
        p3,
    }
}

/// Where side `a` and side `b` meet, as how far along each. Ends within
/// `near` count as met.
fn meet(a: (DVec2, DVec2), b: (DVec2, DVec2), near: f64) -> Result<Option<(f64, f64)>> {
    let (r, s) = (a.1 - a.0, b.1 - b.0);
    let (lr, ls) = (r.length(), s.length());
    if lr <= near || ls <= near {
        return Ok(None);
    }
    let den = r.perp_dot(s);
    if den.abs() <= PARALLEL * lr * ls {
        let apart = (b.0 - a.0).perp_dot(r).abs() / lr;
        let place = |p: DVec2| (p - a.0).dot(r) / lr;
        let (c, d) = (place(b.0), place(b.1));
        if apart <= near && c.min(d) < lr - near && c.max(d) > near {
            return Err(
                "Curve Boolean: the curves run along each other, which it can't cut yet".into(),
            );
        }
        return Ok(None);
    }
    let t = (b.0 - a.0).perp_dot(s) / den;
    let u = (b.0 - a.0).perp_dot(r) / den;
    // Snap to the ends, so a corner on the other curve is met exactly once.
    let snap = |t: f64, length: f64| match t * length {
        d if d.abs() <= near => Some(0.),
        d if (d - length).abs() <= near => Some(1.),
        d if d > 0. && d < length => Some(t),
        _ => None,
    };
    Ok(snap(t, lr).zip(snap(u, ls)))
}

/// `at` counted on a closed curve, where the end is the start.
fn around(path: &Path, at: f64) -> f64 {
    if path.closed && at >= path.sides() as f64 {
        0.
    } else {
        at
    }
}

/// Every place where `a` (the selected curve) and `b` meet, once each. A
/// crossing takes the height of the curve that is first in the mesh (BTY-71).
fn crossings(a: &Path, b: &Path, near: f64) -> Result<Vec<Crossing>> {
    let mut out: Vec<Crossing> = Vec::new();
    for i in 0..a.sides() {
        for j in 0..b.sides() {
            let Some((t, u)) = meet(a.side(i), b.side(j), near)? else {
                continue;
            };
            let at = [around(a, i as f64 + t), around(b, j as f64 + u)];
            // A corner is met by both its sides.
            let same = |c: &Crossing| (0..2).all(|k| (c.at[k] - at[k]).abs() <= SAME_PLACE);
            if out.iter().any(same) {
                continue;
            }
            let p = if a.face < b.face {
                a.point(at[0])
            } else {
                b.point(at[1])
            };
            out.push(Crossing { at, p });
        }
    }
    Ok(out)
}

/// `path`'s points from `from` to `to`, with one at each of `cuts` (place and
/// position). A corner is never cut again and keeps its height.
fn stretch(path: &Path, cuts: &[(f64, DVec3)], from: f64, to: f64) -> Vec<DVec3> {
    let corners = (0..path.p3.len()).map(|i| (i as f64, path.p3[i]));
    let new = cuts.iter().copied().filter(|(at, _)| at.fract() != 0.);
    let mut stops: Vec<(f64, DVec3)> = corners
        .chain(new)
        .filter(|(at, _)| (from..=to).contains(at))
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops.into_iter().map(|(_, p)| p).collect()
}

/// The cuts on side `k` (0 the selected curve, 1 the other), in order.
fn cuts_on(crossings: &[Crossing], k: usize) -> Vec<(f64, DVec3)> {
    let mut cuts: Vec<(f64, DVec3)> = crossings.iter().map(|c| (c.at[k], c.p)).collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    cuts
}

/// The whole of `path` with its crossings as points.
fn whole(path: &Path, cuts: &[(f64, DVec3)]) -> NewCurve {
    NewCurve {
        points: stretch(path, cuts, 0., path.sides() as f64),
        closed: path.closed,
        face: path.face,
    }
}

/// The part of the open `path` between two places on it.
fn part(path: &Path, cuts: &[(f64, DVec3)], from: f64, to: f64) -> NewCurve {
    NewCurve {
        points: stretch(path, cuts, from, to),
        closed: false,
        face: path.face,
    }
}

/// The middle of the longest straight piece of `line` between two places. It
/// is never on the other curve: a crossing would have cut it there, and sides
/// that run along each other are refused.
fn middle_of(line: &Path, from: f64, to: f64) -> DVec2 {
    let mut best = (0., line.p2[0]);
    for i in from as usize..line.sides() {
        let (start, end) = (from.max(i as f64), to.min(i as f64 + 1.));
        if start >= end {
            break;
        }
        let (a, b) = line.side(i);
        let length = a.distance(b) * (end - start);
        if length > best.0 {
            best = (length, a.lerp(b, (start + end) * 0.5 - i as f64));
        }
    }
    best.1
}

/// The parts of `line` inside and outside `square`.
fn sides_of(line: &Path, square: &Path, cuts: &[(f64, DVec3)]) -> [Vec<NewCurve>; 2] {
    let mut stops = vec![0.];
    stops.extend(cuts.iter().map(|c| c.0));
    stops.push(line.sides() as f64);
    let mut out = [Vec::new(), Vec::new()];
    for pair in stops.windows(2) {
        let within = inside(middle_of(line, pair[0], pair[1]), &square.p2);
        out[usize::from(!within)].push(part(line, cuts, pair[0], pair[1]));
    }
    out
}

fn refuse<T>(why: &str) -> Result<T> {
    Err(format!("Curve Boolean: {why}"))
}

/// The table of BTY-30 and Trim's of BTY-32/73/74.
fn square_and_line(
    selected: &Path,
    other: &Path,
    crossings: &[Crossing],
    o: &CurveBooleanOptions,
) -> Result<Vec<NewCurve>> {
    use CurveBooleanOp as Op;
    let line_selected = !selected.closed;
    let (line, square, k) = match line_selected {
        true => (selected, other, 0),
        false => (other, selected, 1),
    };
    let on_line = cuts_on(crossings, k);
    // Where the line only ends on the square it gets no point (BTY-68).
    let inner: Vec<(f64, DVec3)> = (on_line.iter().copied())
        .filter(|&(at, _)| !line.at_end(at))
        .collect();
    let new_square = || whole(square, &cuts_on(crossings, 1 - k));
    if o.trim {
        if inner.len() < on_line.len() {
            return refuse(
                "Trim Open Curves can't tell what to do with a line that ends on the other curve",
            );
        }
        if inner.is_empty() {
            return refuse("Trim Open Curves needs curves that cross");
        }
        return Ok(match (o.op, line_selected) {
            (Op::Slice, true) => match inner.as_slice() {
                [_] => Vec::new(),
                [first, last] => vec![part(line, &inner, first.0, last.0)],
                _ => {
                    return refuse("Trim Open Curves works with a line that crosses at most twice");
                }
            },
            (Op::Union, _) | (Op::Slice | Op::Subtract, false) => vec![new_square()],
            (Op::Intersect, _) | (Op::Subtract, true) => Vec::new(),
        });
    }
    let [inside, outside] = sides_of(line, square, &inner);
    Ok(match (o.op, line_selected) {
        (Op::Slice, true) => vec![whole(line, &inner)],
        (Op::Slice, false) => vec![new_square()],
        (Op::Union, _) => std::iter::once(new_square()).chain(outside).collect(),
        (Op::Intersect, _) => inside,
        (Op::Subtract, true) => outside,
        (Op::Subtract, false) => std::iter::once(new_square()).chain(inside).collect(),
    })
}

/// Two open curves that cross: BTY-31, and with Trim BTY-75/76.
fn two_lines(
    selected: &Path,
    other: &Path,
    crossings: &[Crossing],
    o: &CurveBooleanOptions,
) -> Result<Vec<NewCurve>> {
    use CurveBooleanOp as Op;
    if crossings.is_empty() {
        return refuse("the curves don't cross");
    }
    let ends = |c: &Crossing| selected.at_end(c.at[0]) || other.at_end(c.at[1]);
    if crossings.iter().any(ends) {
        return refuse("one open curve ends on the other, which it can't cut yet");
    }
    let (own, others) = (cuts_on(crossings, 0), cuts_on(crossings, 1));
    if !o.trim {
        return Ok(match o.op {
            Op::Slice | Op::Subtract => vec![whole(selected, &own)],
            Op::Union => vec![whole(selected, &own), whole(other, &others)],
            Op::Intersect => Vec::new(),
        });
    }
    if crossings.len() > 2 {
        return refuse("Trim Open Curves works with curves that cross at most twice");
    }
    if crossings.len() < 2 || o.op == Op::Intersect {
        return Ok(Vec::new());
    }
    let middle = |path: &Path, cuts: &[(f64, DVec3)]| part(path, cuts, cuts[0].0, cuts[1].0);
    let mut out = vec![middle(selected, &own)];
    if o.op == Op::Union {
        out.push(middle(other, &others));
    }
    Ok(out)
}

/// Where a curve crosses itself, as cuts: one on each of the two sides.
fn own_crossings(path: &Path, near: f64) -> Result<Vec<(f64, DVec3)>> {
    let mut cuts: Vec<(f64, DVec3)> = Vec::new();
    let sides = path.sides();
    for i in 0..sides {
        for j in i + 2..sides {
            if path.closed && i == 0 && j == sides - 1 {
                continue; // neighbors, round the start
            }
            if let Some((t, u)) = meet(path.side(i), path.side(j), near)? {
                for at in [i as f64 + t, j as f64 + u] {
                    let at = around(path, at);
                    if !cuts.iter().any(|c| c.0 == at) {
                        cuts.push((at, path.point(at)));
                    }
                }
            }
        }
    }
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(cuts)
}

/// BTY-34: `selected` with a point where it crosses itself and, with
/// `others`, where it crosses one of those.
pub(crate) fn slice_itself(
    mesh: &Mesh,
    selected: usize,
    others: &[usize],
    axis: u8,
) -> Result<Made> {
    let faces: Vec<usize> = std::iter::once(selected)
        .chain(others.iter().copied())
        .collect();
    if faces.iter().any(|&f| !is_straight(mesh, f)) {
        return refuse("Self Intersection works with straight curves only");
    }
    let curves: Vec<Vec<DVec3>> = faces.iter().map(|&f| points_of(mesh, f)).collect();
    let size = size_of(&curves.concat());
    let near = NEAR_SHARE * size;
    let plane = plane(&curves, axis, size)?;
    let path_of = |f: usize| path(mesh, f, &plane);
    let curve = path_of(selected);
    let mut cuts = own_crossings(&curve, near)?;
    for &f in others {
        for (at, p) in cuts_on(&crossings(&curve, &path_of(f), near)?, 0) {
            if !cuts.iter().any(|c| c.0 == at) {
                cuts.push((at, p));
            }
        }
    }
    let mut made = whole(&curve, &cuts);
    for p in &mut made.points {
        *p = plane.place(*p);
    }
    Ok(Made {
        curves: vec![made],
        shared: Vec::new(),
        near,
    })
}

/// The new curves for `selected` against `other`, at least one of them open.
pub(crate) fn open_boolean(
    mesh: &Mesh,
    selected: usize,
    other: usize,
    o: &CurveBooleanOptions,
) -> Result<Made> {
    if !is_straight(mesh, selected) || !is_straight(mesh, other) {
        return refuse("open curves work with straight curves only, so Freeze smooth ones first");
    }
    if o.clip {
        return refuse("Clip doesn't work with open curves yet. Turn it off");
    }
    let line_against_square = is_open_curve(mesh, selected) && !is_open_curve(mesh, other);
    let measured = line_against_square && o.op == CurveBooleanOp::Subtract;
    if o.trim && o.merge && !measured {
        return refuse("Trim Open Curves needs Merge Curves off");
    }
    let curves = [points_of(mesh, selected), points_of(mesh, other)];
    let size = size_of(&curves.concat());
    let near = NEAR_SHARE * size;
    let plane = plane(&curves, o.axis, size)?;
    let (a, b) = (path(mesh, selected, &plane), path(mesh, other, &plane));
    if o.trim {
        for line in [&a, &b] {
            if !line.closed && !own_crossings(line, near)?.is_empty() {
                return refuse("Trim Open Curves can't cut a curve that crosses itself yet");
            }
        }
    }
    let crossings = crossings(&a, &b, near)?;
    let mut curves = if a.closed || b.closed {
        square_and_line(&a, &b, &crossings, o)?
    } else {
        two_lines(&a, &b, &crossings, o)?
    };
    for p in curves.iter_mut().flat_map(|c| &mut c.points) {
        *p = plane.place(*p);
    }
    Ok(Made {
        curves,
        shared: crossings.iter().map(|c| plane.place(c.p)).collect(),
        near,
    })
}
