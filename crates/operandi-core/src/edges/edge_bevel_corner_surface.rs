//! The smooth surface inside a corner where three or more rounded strips
//! meet (EBK-10..13, measured 2026-12-29, issue #2838). `corner_patch` in
//! `edge_bevel_junctions.rs` lays out the polygons; this places the points
//! inside them.
//!
//! Each strip end is an arc from one corner of the opening, `C`, to the
//! next, `C'`, with its middle at `M`. From every `M` a curve runs to the
//! patch's middle point `P`. It leaves `M` the way the arcs beside the strip
//! end do, so the surface carries on from the strips. (It used to be a
//! straight line, which left a dent behind the rim and a spike at `P`.)
//! Between those curves and the arcs, each corner's sector is a Coons patch.
//!
//! Every point is a blend of the opening's own points, so UVs, weights and
//! the other maps follow the same blend.
use super::edge_bevel_junctions::Comb;
use glam::DVec3;
use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

/// Halvings of the quarter turn that find an arc's half angle, to about a
/// billionth. It runs for every strip end while dragging.
const ANGLE_HALVINGS: u32 = 30;

/// Below this angle (in radians) an arc counts as a straight line.
const STRAIGHT: f64 = 1e-4;

fn scaled(comb: &Comb, by: f64) -> impl Iterator<Item = (u32, f64)> + '_ {
    comb.iter().map(move |&(id, w)| (id, w * by))
}

/// The sum of `parts`, each times its factor.
fn blend(parts: &[(&Comb, f64)]) -> Comb {
    let mut sum: BTreeMap<u32, f64> = BTreeMap::new();
    for &(comb, by) in parts {
        for (id, w) in scaled(comb, by) {
            *sum.entry(id).or_default() += w;
        }
    }
    sum.into_iter().filter(|&(_, w)| w != 0.).collect()
}

/// Half the angle of the arc through `points` (an ellipse's arc: the circle
/// it is stretched from; flattened by Depth: the round before that). The line
/// from the first row to the last runs along the chord, and its share of the
/// chord depends on this angle alone. Zero for a straight strip end; where
/// the surface is flat across the edge, `profile` spaces the rows wider apart
/// than on any arc up to a half circle.
fn half_angle(points: &[DVec3]) -> f64 {
    let n = points.len() - 1;
    let chord = points[n] - points[0];
    let share = (points[n - 1] - points[1]).dot(chord) / chord.length_squared();
    let inner = 1. - 2. / n as f64;
    let on_an_arc = share < (FRAC_PI_2 * inner).sin();
    if !on_an_arc {
        return 0.;
    }
    let (mut low, mut high) = (0., FRAC_PI_2);
    for _ in 0..ANGLE_HALVINGS {
        let angle: f64 = (low + high) / 2.;
        // The share grows with the angle.
        if (angle * inner).sin() / angle.sin() < share {
            low = angle;
        } else {
            high = angle;
        }
    }
    low
}

/// One strip's end, as blends of the opening's points.
struct Arc {
    /// Its middle point, also with an odd number of segments, where no row
    /// lies there.
    middle: Comb,
    /// From an end of the arc to where the tangents at that end and at the
    /// middle meet (H - C in EBK-11): at the first end, and at the last.
    lead: [Comb; 2],
}

impl Arc {
    /// `ids` are the strip end's points, corner to corner; three segments
    /// or more.
    fn new(ids: &[u32], at: impl Fn(u32) -> DVec3) -> Self {
        let n = ids.len() - 1;
        let points: Vec<DVec3> = ids.iter().map(|&id| at(id)).collect();
        let angle = half_angle(&points);
        let (first, last) = (vec![(ids[0], 1.)], vec![(ids[n], 1.)]);
        let chord_middle = blend(&[(&first, 0.5), (&last, 0.5)]);
        let middle = if n.is_multiple_of(2) {
            vec![(ids[n / 2], 1.)]
        } else {
            // The two rows beside the middle lie this share of the way from
            // the chord to it.
            let rows = blend(&[(&vec![(ids[n / 2], 1.), (ids[n / 2 + 1], 1.)], 0.5)]);
            let segments = n as f64;
            let share = if angle < STRAIGHT {
                1. - 1. / (segments * segments)
            } else {
                ((angle / segments).cos() - angle.cos()) / (1. - angle.cos())
            };
            blend(&[(&chord_middle, 1. - 1. / share), (&rows, 1. / share)])
        };
        // The tangent at the middle runs along the chord. It cuts the end's
        // tangent this share of the way to the point where both ends' meet.
        let cut = angle.cos() / (1. + angle.cos());
        let lead = [&first, &last]
            .map(|end| blend(&[(&middle, 1.), (&chord_middle, cut - 1.), (end, -cut)]));
        Arc { middle, lead }
    }
}

/// The surface in the opening `ring`: strip corners, each followed by the
/// `n` - 1 rows of the strip end after it.
pub(super) struct CornerSurface<'a> {
    ring: &'a [u32],
    n: usize,
    /// Per strip end: its middle point `M` and the control point `Q` of its
    /// curve to the middle.
    ends: Vec<(Comb, Comb)>,
    /// The patch's middle point (EBK-10).
    middle: Comb,
}

impl<'a> CornerSurface<'a> {
    /// `None` below three segments, where nothing lies between the rim and
    /// the middle point.
    pub fn new(ring: &'a [u32], n: usize, at: impl Fn(u32) -> DVec3) -> Option<Self> {
        if n < 3 {
            return None;
        }
        let k = ring.len() / n;
        let arcs: Vec<Arc> = (0..k)
            .map(|i| {
                let ids: Vec<u32> = (0..=n).map(|j| ring[(i * n + j) % ring.len()]).collect();
                Arc::new(&ids, &at)
            })
            .collect();
        let corners: Comb = (0..k).map(|i| (ring[i * n], 1.)).collect();
        let share = 1. / k as f64;
        let mut parts: Vec<(&Comb, f64)> = arcs.iter().map(|a| (&a.middle, 2. * share)).collect();
        parts.push((&corners, -share));
        let middle = blend(&parts);
        let ends = (0..k)
            .map(|i| {
                // The strip end before this one stops where this one starts,
                // and the one after it starts where this one stops.
                let before = &arcs[(i + k - 1) % k].lead[1];
                let after = &arcs[(i + 1) % k].lead[0];
                let control = blend(&[(&arcs[i].middle, 1.), (before, 0.5), (after, 0.5)]);
                (arcs[i].middle.clone(), control)
            })
            .collect();
        Some(CornerSurface {
            ring,
            n,
            ends,
            middle,
        })
    }

    /// EBK-11: the point at `t` on the curve from strip end `end`'s middle
    /// (0) to the patch's middle (1).
    fn inward(&self, end: usize, t: f64) -> Comb {
        let (from, control) = &self.ends[end];
        blend(&[
            (from, (1. - t) * (1. - t)),
            (control, 2. * t * (1. - t)),
            (&self.middle, t * t),
        ])
    }

    /// EBK-12 and EBK-13: the point in corner `corner`'s sector, `j` rows
    /// along the strip end after the corner and `t` along the one before it.
    /// Half of `n` rows reach the strip ends' middles, so with an odd `n` the
    /// last whole row stops short of them.
    pub fn point(&self, corner: usize, j: usize, t: usize) -> Comb {
        let (len, n) = (self.ring.len(), self.n);
        let k = len / n;
        let before = (corner + k - 1) % k;
        let half = n as f64 / 2.;
        let (u, v) = (j as f64 / half, t as f64 / half);
        let one = |i: usize| -> Comb { vec![(self.ring[i % len], 1.)] };
        blend(&[
            (&one(corner * n + j), 1. - v),
            (&self.inward(before, u), v),
            (&one(corner * n + len - t), 1. - u),
            (&self.inward(corner, v), u),
            (&one(corner * n), -(1. - u) * (1. - v)),
            (&self.ends[corner].0, -u * (1. - v)),
            (&self.ends[before].0, -(1. - u) * v),
            (&self.middle, -u * v),
        ])
    }
}

/// The rule against the measured corners' own rims, so that rims we draw
/// differently (sloped caps, sharp tips) are checked as well.
#[cfg(all(test, operandi_specs))]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeSet;

    /// The measured patch: its rim, starting at a strip corner, and the
    /// points inside it.
    /// The patch is what lies within `reach` of the old corner point: the
    /// strips and faces around it go further out.
    fn patch(
        points: &[DVec3],
        polygons: &[Vec<u32>],
        (tip, reach): (DVec3, f64),
    ) -> (Vec<u32>, Vec<DVec3>) {
        let near = |f: &&Vec<u32>| f.iter().all(|&v| points[v as usize].distance(tip) < reach);
        let quads: Vec<&Vec<u32>> = polygons.iter().filter(near).collect();
        let sides = |f: &[u32]| -> Vec<(u32, u32)> {
            (0..f.len()).map(|i| (f[i], f[(i + 1) % f.len()])).collect()
        };
        let all: BTreeSet<(u32, u32)> = quads.iter().flat_map(|f| sides(f)).collect();
        let next: BTreeMap<u32, u32> = all
            .iter()
            .filter(|&&(a, b)| !all.contains(&(b, a)))
            .copied()
            .collect();
        // A strip corner is in one quad of the patch, a row in two.
        let uses = |v: u32| quads.iter().filter(|f| f.contains(&v)).count();
        let start = *next.keys().find(|&&v| uses(v) == 1).unwrap();
        let mut rim = vec![start];
        while next[rim.last().unwrap()] != start {
            rim.push(next[rim.last().unwrap()]);
        }
        let inside: BTreeSet<u32> = quads.iter().flat_map(|f| f.iter().copied()).collect();
        let inside = inside.iter().filter(|v| !rim.contains(v));
        let inside = inside.map(|&v| points[v as usize]).collect();
        (rim, inside)
    }

    /// How far a point may lie from the measured one, in Insets (the spec's
    /// table, as distances instead of single coordinates).
    fn allowed(case: &str, depth: f64) -> f64 {
        if depth != 100. {
            0.05
        } else if case.contains("5 edges") {
            0.03
        } else {
            0.02
        }
    }

    #[test]
    fn the_surface_follows_the_measured_rims() {
        let mut checked = 0;
        for file in ["corner-cases.json", "corner-cases-2.json"] {
            let path = format!(
                "{}/specifications/edge-bevel-smooth-corner-2026-12-29/{file}",
                env!("OPERANDI_SPECS_DIR")
            );
            let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            for case in doc["cases"].as_array().unwrap() {
                let name = case["case"].as_str().unwrap();
                let n = case["segments"].as_u64().unwrap() as usize;
                // Left alone: corners bending both ways, and a flat T.
                let left = ["mixed", "opposite", "grid, 3 edges"];
                if n < 3 || left.iter().any(|x| name.contains(x)) {
                    continue;
                }
                let list = |key: &str| -> Vec<DVec3> {
                    let list: Vec<[f64; 3]> = serde_json::from_value(case[key].clone()).unwrap();
                    list.into_iter().map(DVec3::from).collect()
                };
                let points = list("points");
                let polygons: Vec<Vec<u32>> =
                    serde_json::from_value(case["polygons"].clone()).unwrap();
                let tip = case["edges"][0][0].as_u64().unwrap() as usize;
                // The flat grid's own polygons are only 0.25 wide.
                let reach = if name.contains("grid") { 0.2 } else { 0.35 };
                let around = (list("input_points")[tip], reach);
                let (rim, inside) = patch(&points, &polygons, around);
                assert_eq!(rim.len() % n, 0, "{name}, {n} segments");
                let surface = CornerSurface::new(&rim, n, |v| points[v as usize]).unwrap();
                let mut ours = Vec::new();
                for corner in 0..rim.len() / n {
                    for (j, t) in (1..=n / 2).flat_map(|j| (1..=n / 2).map(move |t| (j, t))) {
                        let comb = surface.point(corner, j, t);
                        ours.push(comb.iter().map(|&(v, w)| points[v as usize] * w).sum());
                    }
                }
                let gap = |p: &DVec3, to: &[DVec3]| {
                    to.iter().map(|q| p.distance(*q)).fold(f64::MAX, f64::min)
                };
                let there = ours.iter().map(|p| gap(p, &inside));
                let back = inside.iter().map(|p| gap(p, &ours));
                let off = there.chain(back).fold(0., f64::max) / case["inset"].as_f64().unwrap();
                let depth = case["depth_percent"].as_f64().unwrap();
                assert!(
                    off < allowed(name, depth),
                    "{name}, {n} segments, Depth {depth}: off by {off}"
                );
                checked += 1;
            }
        }
        assert!(checked >= 20, "only {checked} cases");
    }
}
