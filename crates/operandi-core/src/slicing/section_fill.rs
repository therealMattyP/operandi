//! The filled cut faces of a section cut: the lines where solids cross one
//! side of the box (`box_cut::section`) turned into triangles.
//!
//! The lines can cross, overlap and lie inside one another (a wall running
//! into a floor, a pipe in concrete, a hollow wall). They all go into one
//! constrained triangulation, which cuts them at their crossings, and each
//! region between lines is filled when the solids wind round it. So
//! overlapping solids fill once, and a shell facing inward inside another
//! leaves its hollow open, also when the two are different items.
//!
//! Where several solids overlap, the one with the smallest outline there
//! shows: a pipe in a wall keeps its own colour, from wherever you look.
//!
//! Lines that don't close (a mesh with a hole in it) have no inside. They
//! are left out, with the lines joined to them, and stay unfilled.
use crate::Result;
use glam::DVec2;
use spade::handles::FixedVertexHandle;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{BTreeMap, HashMap};

/// A line of a solid's outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub ends: [DVec2; 2],
    /// Which of the caller's surfaces (materials) it comes from.
    pub surface: usize,
}

/// Part of the cut face, all of one surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    /// The surface most of the outline round it comes from.
    pub surface: usize,
    /// Counter-clockwise triangles in the box side's 2D coordinates.
    pub triangles: Vec<[DVec2; 3]>,
}

/// The filled cut face of one side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fill {
    /// One face per surface that shows, by surface.
    pub faces: Vec<Face>,
    /// How many separate outlines didn't close and stayed unfilled.
    pub open: usize,
}

/// The box's side in its own coordinates, counter-clockwise.
const SIDE: [DVec2; 4] = [
    DVec2::new(-1., -1.),
    DVec2::new(1., -1.),
    DVec2::new(1., 1.),
    DVec2::new(-1., 1.),
];

/// Numbers closer to zero than this count as zero: the triangulation
/// refuses the very smallest numbers a double can hold.
const TINY: f64 = 1e-100;

/// Fills the part of the box's side that is inside the `solids`, each given
/// by all the lines it crosses the side's plane in.
pub fn fill(solids: &[Vec<Line>]) -> Result<Fill> {
    let mut out = Fill::default();
    let mut outlines = Outlines::default();
    for solid in solids {
        out.open += outlines.add(solid);
    }
    if outlines.lines.is_empty() {
        return Ok(out);
    }
    let windings = Windings::new(&outlines.lines);
    let net = triangulation(&outlines.lines)?;
    let mut faces: BTreeMap<usize, Vec<[DVec2; 3]>> = BTreeMap::new();
    for region in regions(&net) {
        let widest = region
            .iter()
            .max_by(|a, b| doubled_area(a).total_cmp(&doubled_area(b)));
        let Some(widest) = widest else { continue };
        let middle = (widest[0] + widest[1] + widest[2]) / 3.;
        if middle.abs().max_element() >= 1. {
            continue;
        }
        if let Some(outline) = outlines.shown(&windings.round(middle)) {
            faces.entry(outline.surface).or_default().extend(region);
        }
    }
    out.faces = faces
        .into_iter()
        .map(|(surface, triangles)| Face { surface, triangles })
        .collect();
    Ok(out)
}

fn snap_tiny(p: DVec2) -> DVec2 {
    // Adding zero also turns -0 into 0, so equal points have equal bits.
    let snap = |v: f64| if v.abs() < TINY { 0. } else { v + 0. };
    DVec2::new(snap(p.x), snap(p.y))
}

fn doubled_area(t: &[DVec2; 3]) -> f64 {
    (t[1] - t[0]).perp_dot(t[2] - t[0]).abs()
}

/// The different places among the lines' ends.
#[derive(Default)]
struct Points {
    places: Vec<DVec2>,
    index: HashMap<[u64; 2], usize>,
}

impl Points {
    fn at(&mut self, p: DVec2) -> usize {
        *self
            .index
            .entry(p.to_array().map(f64::to_bits))
            .or_insert_with(|| {
                self.places.push(p);
                self.places.len() - 1
            })
    }
}

/// A closed outline: lines of one solid that share ends.
struct Outline {
    /// The surface most of it comes from, by length.
    surface: usize,
    area: f64,
}

/// Every solid's closed outlines.
#[derive(Default)]
struct Outlines {
    closed: Vec<Outline>,
    /// Their lines, each with its outline's place in `closed`.
    lines: Vec<([DVec2; 2], usize)>,
}

impl Outlines {
    /// Adds a solid's outlines and gives how many didn't close.
    fn add(&mut self, solid: &[Line]) -> usize {
        let mut points = Points::default();
        let ends: Vec<[usize; 2]> = solid
            .iter()
            .map(|l| l.ends.map(|p| points.at(snap_tiny(p))))
            .collect();
        let mut open = 0;
        for joined in joined_lines(&ends, points.places.len()) {
            let Some(turned) = closed_order(&joined, &ends, &points.places) else {
                open += 1;
                continue;
            };
            let number = self.closed.len();
            let mut lengths: BTreeMap<usize, f64> = BTreeMap::new();
            let mut area = 0.;
            for (&line, [a, b]) in joined.iter().zip(turned) {
                let (a, b) = (points.places[a], points.places[b]);
                *lengths.entry(solid[line].surface).or_default() += a.distance(b);
                area += a.perp_dot(b) / 2.;
                self.lines.push(([a, b], number));
            }
            let longest = lengths.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
            self.closed.push(Outline {
                surface: longest.map_or(0, |(surface, _)| surface),
                area,
            });
        }
        open
    }

    /// The outline whose solid shows at a place, from how often each winds
    /// round it; `None` where there is no solid.
    fn shown(&self, windings: &BTreeMap<usize, i64>) -> Option<&Outline> {
        if windings.values().sum::<i64>() <= 0 {
            return None;
        }
        windings
            .iter()
            .filter(|&(_, &n)| n > 0)
            .map(|(&number, _)| &self.closed[number])
            .min_by(|a, b| a.area.total_cmp(&b.area))
    }
}

/// The lines (by number) that hang together by shared ends.
fn joined_lines(ends: &[[usize; 2]], points: usize) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..points).collect();
    for &[a, b] in ends {
        let (a, b) = (root(&mut parent, a), root(&mut parent, b));
        parent[a] = b;
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (n, &[a, _]) in ends.iter().enumerate() {
        groups.entry(root(&mut parent, a)).or_default().push(n);
    }
    groups.into_values().collect()
}

fn root(parent: &mut [usize], mut p: usize) -> usize {
    while parent[p] != p {
        parent[p] = parent[parent[p]];
        p = parent[p];
    }
    p
}

/// The ends of the lines `joined` when they close: as many lines arrive at
/// each point as leave it. A plain loop also closes when some of its lines
/// run backwards (a polygon turned round); those are turned to run with the
/// longer part.
fn closed_order(
    joined: &[usize],
    ends: &[[usize; 2]],
    places: &[DVec2],
) -> Option<Vec<[usize; 2]>> {
    let lines: Vec<[usize; 2]> = joined.iter().map(|&n| ends[n]).collect();
    // Per point: arriving less leaving, and the lines there.
    let mut at: HashMap<usize, (i64, Vec<usize>)> = HashMap::new();
    for (n, &[a, b]) in lines.iter().enumerate() {
        for (point, step) in [(a, 1), (b, -1)] {
            let entry = at.entry(point).or_default();
            entry.0 += step;
            entry.1.push(n);
        }
    }
    if at.values().all(|(balance, _)| *balance == 0) {
        return Some(lines);
    }
    if at.values().any(|(_, lines)| lines.len() != 2) {
        return None;
    }
    // One loop: walk round it from the first line.
    let mut turned = lines.clone();
    let mut backwards = 0.;
    let (mut n, mut here) = (0, lines[0][1]);
    for _ in 1..lines.len() {
        let around = &at[&here].1;
        n = if around[0] == n { around[1] } else { around[0] };
        let [a, b] = lines[n];
        let forwards = a == here;
        turned[n] = if forwards { [a, b] } else { [b, a] };
        backwards += places[a].distance(places[b]) * if forwards { 0. } else { 1. };
        here = turned[n][1];
    }
    let length: f64 = (lines.iter())
        .map(|&[a, b]| places[a].distance(places[b]))
        .sum();
    if backwards > length / 2. {
        turned.iter_mut().for_each(|l| l.reverse());
    }
    Some(turned)
}

type Net = ConstrainedDelaunayTriangulation<Point2<f64>>;

/// A triangulation holding every line that reaches the box's side, and the
/// side's own outline, as edges.
fn triangulation(lines: &[([DVec2; 2], usize)]) -> Result<Net> {
    let reaches =
        |[a, b]: &[DVec2; 2]| a.min(*b).max_element() < 1. && a.max(*b).min_element() > -1.;
    let mut points = Points::default();
    let mut edges: Vec<[usize; 2]> = Vec::new();
    let outline = (0..4).map(|k| [SIDE[k], SIDE[(k + 1) % 4]]);
    for l in outline.chain(lines.iter().map(|(l, _)| *l).filter(reaches)) {
        edges.push(l.map(|p| points.at(p)));
    }
    let places = points.places.iter().map(|p| Point2::new(p.x, p.y));
    // The points are all different, so they keep their order.
    let mut net = Net::bulk_load_cdt(places.collect(), Vec::new())
        .map_err(|e| format!("the cut face couldn't be filled: {e}"))?;
    for [a, b] in edges {
        let (a, b) = (
            FixedVertexHandle::from_index(a),
            FixedVertexHandle::from_index(b),
        );
        net.add_constraint_and_split(a, b, |p| p);
    }
    Ok(net)
}

/// The triangles of each region the lines enclose.
fn regions(net: &Net) -> Vec<Vec<[DVec2; 3]>> {
    let mut seen = vec![false; net.num_all_faces()];
    let mut out = Vec::new();
    for start in net.inner_faces() {
        if std::mem::replace(&mut seen[start.fix().index()], true) {
            continue;
        }
        let mut region = Vec::new();
        let mut todo = vec![start];
        while let Some(face) = todo.pop() {
            region.push(face.positions().map(|p| DVec2::new(p.x, p.y)));
            for edge in face.adjacent_edges() {
                if edge.is_constraint_edge() {
                    continue;
                }
                if let Some(next) = edge.rev().face().as_inner()
                    && !std::mem::replace(&mut seen[next.fix().index()], true)
                {
                    todo.push(next);
                }
            }
        }
        out.push(region);
    }
    out
}

/// Lines sorted into bands by height, to count how often each outline winds
/// round a point without going through all of them.
struct Windings<'a> {
    lines: &'a [([DVec2; 2], usize)],
    low: f64,
    height: f64,
    bands: Vec<Vec<usize>>,
}

impl<'a> Windings<'a> {
    fn new(lines: &'a [([DVec2; 2], usize)]) -> Self {
        let ys = || lines.iter().flat_map(|(l, _)| l).map(|p| p.y);
        let low = ys().fold(f64::INFINITY, f64::min);
        let high = ys().fold(f64::NEG_INFINITY, f64::max);
        let count = lines.len().max(1);
        let mut out = Self {
            lines,
            low,
            height: (high - low).max(f64::MIN_POSITIVE) / count as f64,
            bands: vec![Vec::new(); count],
        };
        for (n, ([a, b], _)) in lines.iter().enumerate() {
            for band in out.band(a.y.min(b.y))..=out.band(a.y.max(b.y)) {
                out.bands[band].push(n);
            }
        }
        out
    }

    fn band(&self, y: f64) -> usize {
        // A cast from a float stops at the ends of the range.
        (((y - self.low) / self.height) as usize).min(self.bands.len() - 1)
    }

    /// How many times each outline winds round `p`, counted along the ray
    /// from it to the right.
    fn round(&self, p: DVec2) -> BTreeMap<usize, i64> {
        let mut out = BTreeMap::new();
        for &n in &self.bands[self.band(p.y)] {
            let ([a, b], outline) = self.lines[n];
            if (a.y > p.y) == (b.y > p.y) {
                continue;
            }
            let left_of_line = (b - a).perp_dot(p - a);
            let turn = match b.y > a.y {
                true if left_of_line > 0. => 1,
                false if left_of_line < 0. => -1,
                _ => continue,
            };
            *out.entry(outline).or_default() += turn;
        }
        out
    }
}
