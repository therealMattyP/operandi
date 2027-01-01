//! Cutters that cut without enclosing anything (booleans/EDGE-ON-CUTTERS.md,
//! EOC-01..24): polygons standing edge-on to Axis Drill's axis, which are
//! lines seen along it (EOC-02), and Solid Drill Slice's open cutters
//! (EOC-21). Their triangles cut like any other, but no point is inside them.
//!
//! What an open cutter has and a closed one doesn't are rims, the edges it
//! ends at. A rim that lies on a polygon or meets one of its edges, give or
//! take rounding, is found here, so a cut that ends right there is whole.
use crate::boolean::{Gathered, Input, bbox, triangles_of};
use crate::drill::{Cutter, Flat, Grid, Pieces, area_2d};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Two lines are parallel when the sine of their angle, squared, is this
/// small.
const PARALLEL: f64 = 1e-12;
/// Slack as a share of the run's size, for the front side.
const SLACK: f64 = 1e-7;

/// The polygons of a cutter that enclose nothing, as triangles in work space.
#[derive(Default)]
pub(crate) struct Walls {
    pub(crate) pos: Vec<DVec3>,
    pub(crate) tris: Vec<[u32; 3]>,
    pub(crate) rims: Vec<[DVec3; 2]>,
}

/// A cutter's rims, with the grid that finds the near ones.
pub(crate) struct Rims {
    ends: Vec<[DVec3; 2]>,
    grid: Grid,
}

impl Rims {
    pub(crate) fn new(ends: Vec<[DVec3; 2]>) -> Option<Self> {
        if ends.is_empty() {
            return None;
        }
        let pos: Vec<DVec3> = ends.iter().flatten().copied().collect();
        let lines: Vec<[u32; 3]> = (0..ends.len() as u32)
            .map(|i| [2 * i, 2 * i + 1, 2 * i + 1])
            .collect();
        let grid = Grid::new(&pos, &lines);
        Some(Self { ends, grid })
    }

    fn near(&self, lo: DVec3, hi: DVec3, eps: f64) -> impl Iterator<Item = [DVec3; 2]> {
        let near = self.grid.near(lo, hi, eps);
        near.into_iter().map(|i| self.ends[i as usize])
    }

    /// Where rims meet edge `p`-`q`, as parameters along it.
    pub(crate) fn edge_hits(&self, p: DVec3, q: DVec3, eps: f64) -> Vec<f64> {
        let (lo, hi) = bbox(&[p, q]);
        self.near(lo, hi, eps)
            .flat_map(|rim| line_hits(p, q, rim, eps))
            .collect()
    }

    /// The parts of the rims that lie in polygon `flat`, off its outline.
    pub(crate) fn segments_in(&self, flat: &Flat, eps: f64) -> Vec<(DVec3, DVec3)> {
        let frame = &flat.frame;
        let normal = frame.u.cross(frame.v);
        let on_plane = |p: DVec3| (p - frame.o).dot(normal).abs() <= eps;
        if !flat.pts.iter().all(|&p| on_plane(p)) {
            return Vec::new();
        }
        let (lo, hi) = bbox(&flat.pts);
        let ring = &flat.pts;
        let sides: Vec<[DVec3; 2]> = (0..ring.len())
            .map(|i| [ring[i], ring[(i + 1) % ring.len()]])
            .collect();
        let mut out = Vec::new();
        for [a, b] in self.near(lo, hi, eps) {
            if !(on_plane(a) && on_plane(b)) {
                continue;
            }
            let mut stops = vec![0., 1.];
            for &side in &sides {
                stops.extend(line_hits(a, b, side, eps));
            }
            stops.sort_by(f64::total_cmp);
            for w in stops.windows(2) {
                let [from, middle, to] = [w[0], (w[0] + w[1]) * 0.5, w[1]].map(|t| a.lerp(b, t));
                if from.distance(to) > eps
                    && crate::drill::inside_2d(&flat.flat, frame.flat(middle))
                    && sides.iter().all(|&s| distance_to(middle, s).0 > eps)
                {
                    out.push((from, to));
                }
            }
        }
        out
    }
}

/// How far `p` is from a line, and where along it the nearest point is.
pub(crate) fn distance_to(p: DVec3, [a, b]: [DVec3; 2]) -> (f64, f64) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-300)).clamp(0., 1.);
    (p.distance(a + ab * t), t)
}

/// Where `other` meets line `p`-`q`, as parameters along it: where they
/// cross, and where an end of `other` lies on it.
fn line_hits(p: DVec3, q: DVec3, other: [DVec3; 2], eps: f64) -> Vec<f64> {
    let mut out: Vec<f64> = (other.iter())
        .map(|&end| distance_to(end, [p, q]))
        .filter(|(distance, _)| *distance <= eps)
        .map(|(_, t)| t)
        .collect();
    let (r, s, w) = (q - p, other[1] - other[0], p - other[0]);
    let (rr, ss, rs) = (r.length_squared(), s.length_squared(), r.dot(s));
    let sine = rr * ss - rs * rs;
    if sine > PARALLEL * rr * ss {
        let t = ((rs * s.dot(w) - ss * r.dot(w)) / sine).clamp(0., 1.);
        if distance_to(p + r * t, other).0 <= eps {
            out.push(t);
        }
    }
    out
}

/// Do all of `points` lie in the plane of `tri`? Then nothing crosses
/// anything, whatever rounding says, and the rims have the outline.
pub(crate) fn lies_in(points: &[DVec3], tri: [DVec3; 3], eps: f64) -> bool {
    let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
    points.iter().all(|&p| n.dot(p - tri[0]).abs() <= eps)
}

/// Has Solid Drill something to slice with here, closed or not (EOC-21)?
pub(crate) fn has_polygons(mesh: &Mesh, input: &Input) -> bool {
    !input.faces.iter().any(|&f| mesh.is_polyline(f))
        && (input.faces.iter()).any(|&f| mesh.normal(f) != DVec3::ZERO)
}

impl Walls {
    /// Solid Drill Slice: every polygon of an open cutter as it stands.
    pub(crate) fn add_polygons(
        &mut self,
        g: &Gathered,
        input: &Input,
        centre: DVec3,
    ) -> Result<()> {
        let mesh = &g.combined;
        let base = self.pos.len() as u32;
        let mut index: HashMap<u32, u32> = HashMap::new();
        let mut uses: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for &f in &input.faces {
            if mesh.normal(f) == DVec3::ZERO {
                continue;
            }
            let v = &mesh.faces[f].vertices;
            let points: Vec<DVec3> = v.iter().map(|&i| mesh.vertices[i as usize]).collect();
            let split = triangles_of(&points)
                .map_err(|e| format!("{} has a polygon that can't be used ({e})", input.name))?;
            let at: Vec<u32> = (v.iter())
                .map(|&i| {
                    *index.entry(i).or_insert_with(|| {
                        self.pos.push(mesh.vertices[i as usize] - centre);
                        self.pos.len() as u32 - 1
                    })
                })
                .collect();
            self.tris.extend(split.iter().map(|t| t.map(|c| at[c])));
            for i in 0..at.len() {
                *uses
                    .entry(edge_key(at[i], at[(i + 1) % at.len()]))
                    .or_default() += 1;
            }
        }
        debug_assert!(uses.keys().all(|e| e.0 >= base));
        self.rims.extend(
            (uses.iter())
                .filter(|(_, n)| **n == 1)
                .map(|(&(a, b), _)| [self.pos[a as usize], self.pos[b as usize]]),
        );
        Ok(())
    }

    /// Axis Drill: every line of the picture as a wall that reaches past the
    /// target both ways (EOC-01). `at` puts a point of the picture at a
    /// height along the axis.
    pub(crate) fn of_lines(
        lines: &[[DVec2; 2]],
        at: &dyn Fn(DVec2, f64) -> DVec3,
        reach: f64,
    ) -> Self {
        let mut walls = Self::default();
        for &[a, b] in lines {
            let i = walls.pos.len() as u32;
            let corners = [at(a, -reach), at(b, -reach), at(b, reach), at(a, reach)];
            walls.pos.extend(corners);
            walls.tris.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]);
            walls.rims.push([corners[0], corners[3]]);
            walls.rims.push([corners[1], corners[2]]);
        }
        walls
    }
}

/// Below this share of the run's size squared a polygon covers nothing.
pub(crate) const NO_AREA: f64 = 1e-12;

/// The lines Axis Drill's cutter has in the picture along the axis (EOC-02):
/// its polygons that stand edge-on. Those of a closed shape are left out,
/// since its shadow has their outline already (EOC-09).
pub(crate) fn edge_on_lines(
    g: &Gathered,
    flat: &dyn Fn(DVec3) -> DVec2,
    size: f64,
) -> Vec<[DVec2; 2]> {
    let mesh = &g.combined;
    let mut lines: BTreeMap<[i64; 4], [DVec2; 2]> = BTreeMap::new();
    for input in &g.drivers {
        let shadow = |f: usize| -> Vec<DVec2> {
            let v = &mesh.faces[f].vertices;
            v.iter().map(|&i| flat(mesh.vertices[i as usize])).collect()
        };
        let covers = |f: usize| area_2d(&shadow(f)).abs() > NO_AREA * size * size;
        let polygons: Vec<usize> = (input.faces.iter().copied())
            .filter(|&f| !mesh.is_polyline(f) && mesh.faces[f].vertices.len() >= 3)
            .collect();
        for shell in shells(mesh, &polygons) {
            if shell.closed && shell.polygons.iter().any(|&f| covers(f)) {
                continue;
            }
            for f in shell.polygons.into_iter().filter(|&f| !covers(f)) {
                let Some([a, b]) = line_of(&shadow(f), 1e-9 * size) else {
                    continue;
                };
                // The walls of a tube cut in rings are the same few lines.
                let cell = |x: f64| (x / (1e-9 * size)).round() as i64;
                let (a, b) = match (a.x, a.y) <= (b.x, b.y) {
                    true => (a, b),
                    false => (b, a),
                };
                let key = [cell(a.x), cell(a.y), cell(b.x), cell(b.y)];
                lines.entry(key).or_insert([a, b]);
            }
        }
    }
    lines.into_values().collect()
}

/// The ends of the line all of `points` lie on. None for a single spot, and
/// for a twisted polygon whose shadow folds over itself.
fn line_of(points: &[DVec2], eps: f64) -> Option<[DVec2; 2]> {
    let farthest = |from: DVec2| {
        (points.iter().copied())
            .max_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
            .unwrap_or(from)
    };
    let a = farthest(*points.first()?);
    let b = farthest(a);
    if a.distance(b) <= eps {
        return None;
    }
    let across = (b - a).normalize().perp();
    let straight = points.iter().all(|&p| across.dot(p - a).abs() <= eps);
    straight.then_some([a, b])
}

/// Polygons joined at their points.
struct Shell {
    polygons: Vec<usize>,
    /// No edge has only one polygon.
    closed: bool,
}

fn shells(mesh: &Mesh, polygons: &[usize]) -> Vec<Shell> {
    let mut at_point: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut uses: HashMap<(u32, u32), usize> = HashMap::new();
    let ring = |f: usize| &mesh.faces[f].vertices;
    for &f in polygons {
        let v = ring(f);
        for i in 0..v.len() {
            at_point.entry(v[i]).or_default().push(f);
            *uses
                .entry(edge_key(v[i], v[(i + 1) % v.len()]))
                .or_default() += 1;
        }
    }
    let mut seen: HashSet<usize> = HashSet::new();
    let mut out = Vec::new();
    for &seed in polygons {
        if !seen.insert(seed) {
            continue;
        }
        let mut found = vec![seed];
        let mut next = 0;
        while let Some(&f) = found.get(next) {
            next += 1;
            for v in ring(f) {
                // Taken out, so each point is looked at once.
                for n in at_point.remove(v).unwrap_or_default() {
                    if seen.insert(n) {
                        found.push(n);
                    }
                }
            }
        }
        let closed = found.iter().all(|&f| {
            let v = ring(f);
            (0..v.len()).all(|i| uses[&edge_key(v[i], v[(i + 1) % v.len()])] > 1)
        });
        out.push(Shell {
            polygons: found,
            closed,
        });
    }
    out
}

/// A cut line in one target polygon, seen along the axis.
struct Seen {
    source: usize,
    ends: [DVec2; 2],
    height: f64,
}

/// EOC-11: the target polygons Front Face Only cuts when the cutter is all
/// lines: those that face it, where it reaches up to them or beyond (BTY-23,
/// BTY-27). It looks towards minus `along`.
pub(crate) fn front_sides_of_lines(
    g: &Gathered,
    pieces: &Pieces,
    along: DVec3,
    size: f64,
) -> Result<HashSet<usize>> {
    let mesh = &g.combined;
    let base = mesh.vertices.len();
    let e1 = along.any_orthonormal_vector();
    let e2 = along.cross(e1);
    let flat = |p: DVec3| DVec2::new(p.dot(e1), p.dot(e2));
    let slack = SLACK * size;
    let point = |v: u32| match (v as usize).checked_sub(base) {
        None => mesh.vertices[v as usize],
        Some(new) => pieces.new_points[new],
    };
    let mut seen: BTreeMap<(usize, (u32, u32)), Seen> = BTreeMap::new();
    for (face, _) in &pieces.faces {
        if mesh.normal(face.template).dot(along) <= SLACK {
            continue;
        }
        let v = &face.vertices;
        for i in 0..v.len() {
            let edge = edge_key(v[i], v[(i + 1) % v.len()]);
            if !pieces.lines.contains(&edge) {
                continue;
            }
            let (a, b) = (point(edge.0), point(edge.1));
            let middle = (a + b) * 0.5;
            let height = middle.dot(along);
            if top_at(g, &flat, along, flat(middle), slack).is_some_and(|top| top >= height - slack)
            {
                let line = Seen {
                    source: face.template,
                    ends: [flat(a), flat(b)],
                    height,
                };
                seen.insert((face.template, edge), line);
            }
        }
    }
    let seen: Vec<Seen> = seen.into_values().collect();
    for (i, a) in seen.iter().enumerate() {
        for b in &seen[i + 1..] {
            if a.source != b.source
                && (a.height - b.height).abs() > slack
                && overlap(a.ends, b.ends, slack)
            {
                return Err(
                    "Front Face Only can't tell the front side here: the cutter reaches more than one that faces it"
                        .into(),
                );
            }
        }
    }
    Ok(seen.into_iter().map(|s| s.source).collect())
}

/// How far up along the axis the cutter's lines reach over `q`.
fn top_at(
    g: &Gathered,
    flat: &dyn Fn(DVec3) -> DVec2,
    along: DVec3,
    q: DVec2,
    slack: f64,
) -> Option<f64> {
    let mesh = &g.combined;
    let mut top: Option<f64> = None;
    for &f in g.drivers.iter().flat_map(|d| &d.faces) {
        let v = &mesh.faces[f].vertices;
        for i in 0..v.len() {
            let ends = [v[i], v[(i + 1) % v.len()]].map(|k| mesh.vertices[k as usize]);
            let [a, b] = ends.map(|p| flat(p).extend(0.));
            let (distance, t) = distance_to(q.extend(0.), [a, b]);
            if distance <= slack {
                let height = match a.distance(b) <= slack {
                    true => ends[0].dot(along).max(ends[1].dot(along)),
                    false => ends[0].lerp(ends[1], t).dot(along),
                };
                top = Some(top.map_or(height, |top| top.max(height)));
            }
        }
    }
    top
}

/// Do two lines of the picture lie on each other for more than a point?
fn overlap(a: [DVec2; 2], b: [DVec2; 2], slack: f64) -> bool {
    let r = a[1] - a[0];
    let length = r.length();
    if length <= slack {
        return false;
    }
    let r = r / length;
    if b.iter().any(|&p| r.perp_dot(p - a[0]).abs() > slack) {
        return false;
    }
    let [from, to] = b.map(|p| r.dot(p - a[0]));
    from.max(to).min(length) - from.min(to).max(0.) > slack
}

/// The cut lines still there in the polygons `kept`.
pub(crate) fn kept_lines<'a>(
    lines: &BTreeSet<(u32, u32)>,
    kept: impl Iterator<Item = &'a Vec<u32>>,
) -> BTreeSet<(u32, u32)> {
    if lines.is_empty() {
        return BTreeSet::new();
    }
    kept.flat_map(|v| (0..v.len()).map(|i| edge_key(v[i], v[(i + 1) % v.len()])))
        .filter(|edge| lines.contains(edge))
        .collect()
}

impl Cutter {
    /// EOC-05: what to say when nothing can be inside the cutter.
    pub(crate) fn nothing_inside(&self, op: crate::DrillOp, material: &str) -> Option<String> {
        use crate::DrillOp::{Core, Slice, Stencil, Tunnel};
        if self.encloses() {
            return None;
        }
        match op {
            Tunnel => Some("the cutter encloses nothing, so nothing was removed".into()),
            Stencil => Some(format!(
                "the cutter encloses nothing, so nothing got {material}"
            )),
            Core | Slice => None,
        }
    }
}
