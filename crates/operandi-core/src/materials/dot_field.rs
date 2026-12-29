//! Soft round dots at points in space, for a texture (Stitch Holes, spec
//! STM-14): each is a small ball, and any surface passing through one gets
//! a spot. Overlapping dots show as the nearest one.
//!
//! A long seam has thousands of dots, too many to measure the distance to
//! for every pixel. [`DotField`] sorts them into boxes one dot wide, in a
//! table where a point's box is found by one sum ([`DotField::slot`]) and
//! holds the few dots that reach into it. The CPU ([`DotField::strength`]),
//! the viewport ([`WGSL`]) and Cycles ([`DotField::cycles_nodes`]) all read
//! this one table, so they agree.
use crate::node_graph::{FlatGraph, FlatLink, FlatNode, FlatValue};
use glam::DVec3;
use std::collections::{BTreeMap, HashSet};

/// Boxes along one side of the field at most: their numbers stay exact in
/// the graphics card's 32-bit floats, times [`MAX_FACTOR`].
const MAX_BOXES: f64 = (1u64 << 17) as f64;
/// Places in the table at most, and the largest factor of a side's sum:
/// their product is exact in a 32-bit float with room to spare.
const MAX_SLOTS: usize = 1 << 17;
const EXACT: u64 = 1 << 22;
const MAX_FACTOR: u64 = 1 << 12;
/// Sums tried for the table; the one that spreads the boxes best is kept.
const TRIES: u64 = 24;
/// A box takes in dots this share of a radius outside it, against rounding.
const MARGIN: f64 = 1e-3;
/// Dots closer than this share of a radius are one dot.
const SAME: f64 = 1e-6;
/// Where an unused place in the table puts its dot: out of reach.
const NOWHERE: f64 = 1e9;
/// The soft edge: how much steeper than a straight line it is (STM-14).
const EDGE: f64 = 3.;

/// Dots of one size, ready to look up.
#[derive(Debug, PartialEq)]
pub struct DotField {
    points: Vec<[f64; 3]>,
    radius: f64,
    origin: DVec3,
    /// A box's side.
    side: f64,
    /// How a box's numbers make its place in the table.
    factors: [u64; 3],
    slots: usize,
    /// Dots kept for each place.
    depth: usize,
    /// `slots` × `depth` centres, from `origin`.
    table: Vec<[f64; 3]>,
}

/// How strong a dot is at `t`, 0 at its edge to 1 at its centre: half
/// strength at half the radius (STM-14).
pub fn soft_edge(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    if t < 0.5 {
        t / (1. + EDGE * (1. - 2. * t))
    } else {
        1. - (1. - t) / (1. + EDGE * (2. * t - 1.))
    }
}

impl DotField {
    /// Dots of `radius` at `points`; `None` with no dots, or numbers no
    /// dot can have.
    pub fn new(points: impl IntoIterator<Item = DVec3>, radius: f64) -> Option<Self> {
        if !radius.is_finite() || radius <= 0. {
            return None;
        }
        let mut seen = HashSet::new();
        let points: Vec<DVec3> = (points.into_iter())
            .filter(|p| p.is_finite())
            .filter(|p| seen.insert((*p / (radius * SAME)).round().to_array().map(f64::to_bits)))
            .collect();
        let first = *points.first()?;
        let (lo, hi) = (points.iter()).fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let side = (2. * radius).max((hi - lo).max_element() / MAX_BOXES);
        // A box of room all round, so no dot reaches a negative one.
        let origin = lo - DVec3::splat(side + radius);
        let mut boxes: BTreeMap<[u64; 3], Vec<usize>> = BTreeMap::new();
        for (i, p) in points.iter().enumerate() {
            for at in reached(*p - origin, radius * (1. + MARGIN), side) {
                boxes.entry(at).or_default().push(i);
            }
        }
        let (factors, slots, depth) = spread(&boxes);
        let mut table = vec![[NOWHERE; 3]; slots * depth];
        let mut used = vec![0usize; slots];
        for (at, dots) in &boxes {
            let slot = slot(*at, factors, slots);
            for &i in dots {
                table[slot * depth + used[slot]] = (points[i] - origin).to_array();
                used[slot] += 1;
            }
        }
        Some(Self {
            points: points.into_iter().map(|p| p.to_array()).collect(),
            radius,
            origin,
            side,
            factors,
            slots,
            depth,
            table,
        })
    }
    /// The dots' centres.
    pub fn points(&self) -> &[[f64; 3]] {
        &self.points
    }
    pub fn radius(&self) -> f64 {
        self.radius
    }
    /// How strong the nearest dot is at `p`: 0 outside them all.
    pub fn strength(&self, p: [f64; 3]) -> f64 {
        let p = DVec3::from(p) - self.origin;
        let at = (p / self.side).floor();
        if !p.is_finite() || at.min_element() < 0. {
            return 0.;
        }
        let slot = slot(at.to_array().map(|v| v as u64), self.factors, self.slots);
        let near = (self.table[slot * self.depth..][..self.depth].iter())
            .map(|c| DVec3::from(*c).distance(p))
            .fold(f64::INFINITY, f64::min);
        soft_edge(1. - near / self.radius)
    }
    /// The field as rows for [`WGSL`]'s `op_dots`.
    pub fn rows(&self) -> Vec<[f64; 4]> {
        let (o, f) = (self.origin, self.factors.map(|f| f as f64));
        let head = [
            [o.x, o.y, o.z, self.radius],
            [f[0], f[1], f[2], self.side],
            [self.slots as f64, self.depth as f64, 0., 0.],
        ];
        (head.into_iter())
            .chain(self.table.iter().map(|c| [c[0], c[1], c[2], 0.]))
            .collect()
    }
}

/// The boxes of `side` that a ball at `p` reaches into.
fn reached(p: DVec3, radius: f64, side: f64) -> impl Iterator<Item = [u64; 3]> {
    let [lo, hi] = [p - radius, p + radius].map(|c| (c / side).floor().max(DVec3::ZERO));
    let [lo, hi] = [lo, hi].map(|c| c.to_array().map(|v| v as u64));
    (lo[0]..=hi[0])
        .flat_map(move |x| (lo[1]..=hi[1]).map(move |y| (x, y)))
        .flat_map(move |(x, y)| (lo[2]..=hi[2]).map(move |z| [x, y, z]))
        .filter(move |at| {
            let corner = DVec3::from(at.map(|v| v as f64)) * side;
            p.clamp(corner, corner + side).distance(p) <= radius
        })
}

/// The place in the table of box `at`: the sum of its numbers, each times a
/// factor, wrapped round the table.
fn slot(at: [u64; 3], factors: [u64; 3], slots: usize) -> usize {
    let n = slots as u64;
    let sum: u64 = (0..3).map(|k| at[k] % n * factors[k] % n).sum();
    (sum % n) as usize
}

/// The factors that spread `boxes` best, the places in the table and the
/// dots kept for each.
fn spread(boxes: &BTreeMap<[u64; 3], Vec<usize>>) -> ([u64; 3], usize, usize) {
    // Odd, so it shares fewer divisors with the even steps boxes come in.
    let slots = (boxes.len() * 2 + 1).min(MAX_SLOTS - 1);
    let most = (EXACT / slots as u64).clamp(2, MAX_FACTOR);
    let mut best = ([1; 3], usize::MAX);
    let mut used = vec![0usize; slots];
    for n in 0..TRIES {
        let random = |k| crate::duplication::surface_generator::mix(0, 0, n, k) % most + 1;
        let factors = [random(0), random(1), random(2)];
        used.fill(0);
        for (at, dots) in boxes {
            used[slot(*at, factors, slots)] += dots.len();
        }
        let depth = used.iter().copied().max().unwrap_or(1);
        if depth < best.1 {
            best = (factors, depth);
        }
    }
    (best.0, slots, best.1)
}

/// `op_dots(p, h)`: [`DotField::strength`] of the field whose
/// [`DotField::rows`] start at `op_params[h]`.
pub const WGSL: &str = r#"
fn op_dots(world: vec3<f32>, h: u32) -> f32 {
  let r0 = op_params[h];
  let r1 = op_params[h + 1u];
  let r2 = op_params[h + 2u];
  let p = world - r0.xyz;
  let at = floor(p / r1.w);
  if (min(at.x, min(at.y, at.z)) < 0.0 || max(at.x, max(at.y, at.z)) > 1048576.0) { return 0.0; }
  let n = u32(r2.x);
  let w = (vec3<u32>(at) % vec3<u32>(n)) * vec3<u32>(r1.xyz) % vec3<u32>(n);
  let first = h + 3u + ((w.x + w.y + w.z) % n) * u32(r2.y);
  var near = 1.0e9;
  for (var i = 0u; i < u32(r2.y); i++) {
    near = min(near, distance(p, op_params[first + i].xyz));
  }
  let t = clamp(1.0 - near / r0.w, 0.0, 1.0);
  if (t < 0.5) { return t / (1.0 + 3.0 * (1.0 - 2.0 * t)); }
  return 1.0 - (1.0 - t) / (1.0 + 3.0 * (2.0 * t - 1.0));
}
"#;

/// Builds a [`FlatGraph`] a node at a time.
struct Nodes(FlatGraph);

/// What a node's input takes: numbers, or an earlier node's output.
enum From<'a> {
    Number(f64),
    Vector([f64; 3]),
    Node(usize, &'a str),
}

impl Nodes {
    fn add(&mut self, cycles: &'static str, kind: &str, inputs: &[(&str, From)]) -> usize {
        let to = self.0.nodes.len();
        let mut values = Vec::new();
        if !kind.is_empty() {
            values.push(("Type".to_owned(), FlatValue::Text(kind.to_owned())));
        }
        for (socket, from) in inputs {
            let to_socket = (*socket).to_owned();
            match from {
                From::Number(v) => values.push((to_socket, FlatValue::Float(*v))),
                From::Vector(v) => values.push((to_socket, FlatValue::Vec3(*v))),
                From::Node(from, out) => self.0.links.push(FlatLink {
                    from: *from,
                    from_socket: (*out).to_owned(),
                    to,
                    to_socket,
                }),
            }
        }
        self.0.nodes.push(FlatNode {
            cycles,
            name: String::new(),
            values,
        });
        to
    }
    fn math(&mut self, kind: &str, a: From, b: From) -> usize {
        self.add("math", kind, &[("Value1", a), ("Value2", b)])
    }
    fn vector(&mut self, kind: &str, a: From, b: From) -> usize {
        self.add("vector_math", kind, &[("Vector1", a), ("Vector2", b)])
    }
}

/// A node's number.
fn value(node: usize) -> From<'static> {
    From::Node(node, "Value")
}
/// A node's vector.
fn vector(node: usize) -> From<'static> {
    From::Node(node, "Vector")
}

impl DotField {
    /// [`Self::strength`] as Cycles nodes, for the point that driver
    /// `point` gives; the last node's "Value" is the strength. The table is
    /// a colour ramp read one entry at a time.
    pub fn cycles_nodes(&self, point: usize) -> FlatGraph {
        use From::{Number, Vector};
        let mut g = Nodes(FlatGraph::default());
        let n = self.slots as f64;
        let place = g.vector("subtract", Vector([0.; 3]), Vector(self.origin.to_array()));
        let input = ("Vector1".to_owned(), FlatValue::Driven(point));
        g.0.nodes[place].values.retain(|(s, _)| s != "Vector1");
        g.0.nodes[place].values.push(input);
        let scaled = g.vector("divide", vector(place), Vector([self.side; 3]));
        let at = g.vector("floor", vector(scaled), Vector([0.; 3]));
        // Points off the field's low side find some box too; what is in it
        // is out of their reach.
        let at = g.vector("absolute", vector(at), Vector([0.; 3]));
        let at = g.vector("modulo", vector(at), Vector([n; 3]));
        let factors = Vector(self.factors.map(|f| f as f64));
        let at = g.vector("multiply", vector(at), factors);
        let at = g.vector("modulo", vector(at), Vector([n; 3]));
        let sum = g.vector("dot_product", vector(at), Vector([1.; 3]));
        let slot = g.math("modulo", value(sum), Number(n));
        // The entry's middle, so rounding can't pick its neighbour.
        let middle = g.math("add", value(slot), Number(0.5));
        let entry = g.math("divide", value(middle), Number((n - 1.).max(1.)));
        let mut near = None;
        for k in 0..self.depth {
            // One ramp for each place's first dot, one for its second...
            let column = self.table.iter().skip(k).step_by(self.depth);
            let column = column.map(|c| [c[0], c[1], c[2], 1.]).collect();
            let centre = g.add("rgb_ramp", "", &[("Fac", value(entry))]);
            let settings = &mut g.0.nodes[centre].values;
            settings.push(("Ramp".to_owned(), FlatValue::Ramp(column)));
            settings.push(("Interpolate".to_owned(), FlatValue::Bool(false)));
            let gap = g.vector("distance", vector(place), From::Node(centre, "Color"));
            near = Some(match near {
                None => gap,
                Some(so_far) => g.math("minimum", value(so_far), value(gap)),
            });
        }
        soft_edge_nodes(&mut g, near.unwrap_or(place), self.radius);
        g.0
    }
}

/// [`soft_edge`] as nodes, for the distance node `near` gives.
fn soft_edge_nodes(g: &mut Nodes, near: usize, radius: f64) {
    use From::Number;
    let share = g.math("divide", value(near), Number(radius));
    let t = g.math("subtract", Number(1.), value(share));
    let t = g.math("maximum", value(t), Number(0.));
    // The two halves are one curve turned round: worked out from the
    // nearer end, then turned back for the inner half.
    let rest = g.math("subtract", Number(1.), value(t));
    let end = g.math("minimum", value(t), value(rest));
    let below = g.math("multiply", value(end), Number(-2. * EDGE));
    let below = g.math("add", value(below), Number(1. + EDGE));
    let outer = g.math("divide", value(end), value(below));
    let inner = g.math("subtract", Number(1.), value(outer));
    let is_inner = g.math("greater_than", value(t), Number(0.5));
    let step = g.math("subtract", value(inner), value(outer));
    let step = g.math("multiply", value(step), value(is_inner));
    g.math("add", value(outer), value(step));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// STM-14's curve: half strength at half the radius, soft at both ends.
    #[test]
    fn the_edge_is_the_measured_curve() {
        for (t, want) in [(0., 0.), (0.25, 0.1), (0.5, 0.5), (0.75, 0.9), (1., 1.)] {
            assert!((soft_edge(t) - want).abs() < 1e-12, "{t}");
        }
    }

    /// Every lookup agrees with measuring the distance to every dot, for a
    /// long seam, a small knot of overlapping dots and one dot.
    #[test]
    fn the_table_finds_the_nearest_dot() {
        let seam = |n: u32, step: f64| {
            (0..n).map(move |i| {
                let a = f64::from(i) * step;
                DVec3::new(a.sin() * 3., a.cos() * 0.5 - 40., a * 0.7)
            })
        };
        for (points, radius) in [
            (seam(4000, 0.002).collect::<Vec<_>>(), 0.0005),
            (seam(60, 0.0001).collect(), 0.001),
            (vec![DVec3::new(1e3, -5., 2.)], 0.25),
        ] {
            let field = DotField::new(points.iter().copied(), radius).unwrap();
            let mut hits = 0;
            for (i, c) in points.iter().enumerate() {
                for k in 0..6u32 {
                    let a = f64::from(k) + i as f64;
                    let p = *c + DVec3::new(a.sin(), a.cos(), (a * 1.7).sin()) * radius * 0.8;
                    let near = points.iter().map(|c| c.distance(p));
                    let near = near.fold(f64::INFINITY, f64::min);
                    let want = soft_edge(1. - near / radius);
                    let got = field.strength(p.to_array());
                    assert!((got - want).abs() < 1e-9, "{p}: {got}, {want}");
                    hits += u32::from(want > 0.);
                }
            }
            assert!(hits > 0);
            assert_eq!(field.strength([-500., 0., 0.]), 0.);
        }
    }

    /// A long seam's table stays small, with few dots to look at per point.
    #[test]
    fn a_long_seam_is_quick_to_look_up() {
        let dots = (0..20_000).map(|i| DVec3::new(f64::from(i) * 0.005, 0., 0.));
        let field = DotField::new(dots, 0.0005).unwrap();
        assert!(field.depth <= 8, "{}", field.depth);
    }

    #[test]
    fn no_dots_or_no_size_is_no_field() {
        assert!(DotField::new([], 0.1).is_none());
        assert!(DotField::new([DVec3::ZERO], 0.).is_none());
        assert!(DotField::new([DVec3::ZERO], f64::NAN).is_none());
        // Dots on the same place are one.
        assert_eq!(
            DotField::new([DVec3::ONE; 5], 0.1).unwrap().points().len(),
            1
        );
    }
}
