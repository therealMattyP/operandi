//! One tile of `quad_fill`: a small ring of points filled with as few good
//! quads as possible, with new points on the outline or one in the middle
//! where that helps.
use glam::DVec2;

/// An outline edge, in the outline's direction.
pub(crate) type Edge = [u32; 2];

/// A tile's border, counter-clockwise.
#[derive(Default)]
pub(crate) struct Ring {
    pub points: Vec<(u32, DVec2)>,
    /// Edge i runs from point i to the next; `Some` when it's on the
    /// outline, so it may get new points.
    pub edges: Vec<Option<Edge>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Corner {
    /// One of the shape's points.
    Given(u32),
    /// One of `TileFill::extra`.
    Extra(usize),
}

#[derive(Debug)]
pub(crate) struct TileFill {
    /// The number of quads plus what their shapes cost.
    pub cost: f64,
    pub quads: Vec<[Corner; 4]>,
    /// The new points; `Some` with the outline edge and how far along it.
    pub extra: Vec<(DVec2, Option<(Edge, f64)>)>,
}

/// Most new outline points in one tile.
const MAX_NEW: usize = 3;
/// New points keep this far from an edge's ends, as a share of its length.
const END_GAP: f64 = 0.12;
/// Two choices on one edge closer than this (same share) count as one.
const SAME_PLACE: f64 = 0.08;

/// What a quad's shape costs, on top of 1 for the quad itself: nothing for
/// a rectangle, and quickly more once a corner nears 0 or 180 degrees.
/// `None` when it isn't a proper convex quad.
fn shape_cost(q: [DVec2; 4]) -> Option<f64> {
    const SQUARE_WEIGHT: f64 = 0.5;
    /// From this far off a right angle, in degrees, a corner looks bad.
    const BAD_FROM: f64 = 55.;
    const BAD_WEIGHT: f64 = 1.5;
    /// A corner flatter than this, in degrees off a right angle, is out.
    const LIMIT: f64 = 89.9;
    let mut worst: f64 = 0.;
    for i in 0..4 {
        let (to_next, to_last) = (q[(i + 1) % 4] - q[i], q[(i + 3) % 4] - q[i]);
        let angle = to_next
            .perp_dot(to_last)
            .atan2(to_next.dot(to_last))
            .to_degrees();
        if angle <= 0. {
            return None;
        }
        worst = worst.max((angle - 90.).abs());
    }
    if worst > LIMIT {
        return None;
    }
    let bad = ((worst - BAD_FROM) / (90. - BAD_FROM)).max(0.);
    Some(SQUARE_WEIGHT * (worst / 90.).powi(2) + BAD_WEIGHT * bad * bad)
}

/// A place for a new point: on ring edge `edge`, `along` from its start.
#[derive(Clone, Copy)]
struct Place {
    edge: usize,
    along: f64,
}

/// The cheapest fill of the ring, or `None`.
pub(crate) fn fill_tile(ring: &Ring) -> Option<TileFill> {
    let places = places(ring);
    let n = ring.points.len();
    let mut best: Option<TileFill> = None;
    let mut chosen = Vec::new();
    for new in (0..=MAX_NEW).filter(|new| (n + new).is_multiple_of(2) && n + new >= 4) {
        // Even perfect quads would cost this much.
        let least = ((n + new) / 2 - 1) as f64;
        if best.as_ref().is_some_and(|b| b.cost <= least) {
            break;
        }
        choose(&places, 0, new, &mut chosen, &mut |chosen| {
            let border = Border::new(ring, chosen);
            for found in [border.cut(), border.star()].into_iter().flatten() {
                if best.as_ref().is_none_or(|b| found.cost < b.cost) {
                    best = Some(found);
                }
            }
        });
    }
    best
}

/// Where new points may go: the middle of each outline edge, and straight
/// across from the tile's other points.
fn places(ring: &Ring) -> Vec<Place> {
    let n = ring.points.len();
    let mut out: Vec<Place> = Vec::new();
    for (edge, _) in ring.edges.iter().enumerate().filter(|(_, e)| e.is_some()) {
        let (a, b) = (ring.points[edge].1, ring.points[(edge + 1) % n].1);
        let first = out.len();
        let across = ring
            .points
            .iter()
            .map(|(_, p)| (*p - a).dot(b - a) / (b - a).length_squared())
            .filter(|t| (END_GAP..=1. - END_GAP).contains(t));
        for along in across.chain([0.5]) {
            if out[first..]
                .iter()
                .all(|p| (p.along - along).abs() > SAME_PLACE)
            {
                out.push(Place { edge, along });
            }
        }
        out[first..].sort_by(|a, b| a.along.total_cmp(&b.along));
    }
    out
}

/// Calls `f` with every choice of `count` of the places.
fn choose(
    places: &[Place],
    from: usize,
    count: usize,
    chosen: &mut Vec<Place>,
    f: &mut impl FnMut(&[Place]),
) {
    if count == 0 {
        f(chosen);
        return;
    }
    for i in from..places.len() {
        chosen.push(places[i]);
        choose(places, i + 1, count - 1, chosen, f);
        chosen.pop();
    }
}

/// The ring with the chosen new points in it.
struct Border {
    corners: Vec<(Corner, DVec2)>,
    extra: Vec<(DVec2, Option<(Edge, f64)>)>,
}

impl Border {
    /// `chosen` is in ring order.
    fn new(ring: &Ring, chosen: &[Place]) -> Self {
        let n = ring.points.len();
        let mut corners = Vec::with_capacity(n + chosen.len());
        let mut extra = Vec::with_capacity(chosen.len() + 1);
        for (i, &(index, p)) in ring.points.iter().enumerate() {
            corners.push((Corner::Given(index), p));
            let to = ring.points[(i + 1) % n].1;
            for place in chosen.iter().filter(|c| c.edge == i) {
                let at = p.lerp(to, place.along);
                corners.push((Corner::Extra(extra.len()), at));
                extra.push((at, ring.edges[i].map(|e| (e, place.along))));
            }
        }
        Self { corners, extra }
    }

    fn quad_cost(&self, q: [usize; 4]) -> Option<f64> {
        let c = q.map(|i| self.corners[i].0);
        // A tile closed round a hole meets itself: no point twice.
        if (0..4).any(|i| c[i + 1..].contains(&c[i])) {
            return None;
        }
        shape_cost(q.map(|i| self.corners[i].1)).map(|s| 1. + s)
    }

    /// Cuts the ring into quads corner to corner. `best[i][j]` is the
    /// cheapest way to fill the part from corner i round to j, whose quad
    /// on the line i to j has its other corners at the two stored.
    fn cut(&self) -> Option<TileFill> {
        let n = self.corners.len();
        let mut best = vec![(f64::INFINITY, 0, 0); n * n];
        let filled = |best: &[(f64, usize, usize)], i: usize, j: usize| {
            if j == i + 1 { 0. } else { best[i * n + j].0 }
        };
        for span in (3..n).step_by(2) {
            for i in 0..n - span {
                let j = i + span;
                for k in (i + 1..j).step_by(2) {
                    for l in (k + 1..j).step_by(2) {
                        let rest = filled(&best, i, k) + filled(&best, k, l) + filled(&best, l, j);
                        if rest >= best[i * n + j].0 {
                            continue;
                        }
                        if let Some(c) = self.quad_cost([i, k, l, j])
                            && rest + c < best[i * n + j].0
                        {
                            best[i * n + j] = (rest + c, k, l);
                        }
                    }
                }
            }
        }
        let cost = best[n - 1].0;
        if !cost.is_finite() {
            return None;
        }
        let mut quads = Vec::with_capacity(n / 2 - 1);
        let mut open = vec![(0, n - 1)];
        while let Some((i, j)) = open.pop() {
            if j == i + 1 {
                continue;
            }
            let (_, k, l) = best[i * n + j];
            quads.push([i, k, l, j].map(|c| self.corners[c].0));
            open.extend([(i, k), (k, l), (l, j)]);
        }
        Some(TileFill {
            cost,
            quads,
            extra: self.extra.clone(),
        })
    }

    /// Quads around one new point in the middle, joined to every other
    /// corner of the ring.
    fn star(&self) -> Option<TileFill> {
        let n = self.corners.len();
        if n < 6 {
            return None;
        }
        let mut best: Option<TileFill> = None;
        let mean = |step: usize, from: usize| {
            let on: Vec<DVec2> = (from..n).step_by(step).map(|i| self.corners[i].1).collect();
            on.iter().sum::<DVec2>() / on.len() as f64
        };
        for first in 0..2 {
            for middle in [mean(1, 0), mean(2, first)] {
                let mut cost = 0.;
                let mut quads = Vec::with_capacity(n / 2);
                for i in (first..n + first).step_by(2) {
                    let c = [i, i + 1, i + 2].map(|k| self.corners[k % n]);
                    let given = c.map(|c| c.0);
                    let Some(shape) = shape_cost([middle, c[0].1, c[1].1, c[2].1])
                        .filter(|_| given[0] != given[2])
                    else {
                        cost = f64::INFINITY;
                        break;
                    };
                    cost += 1. + shape;
                    quads.push([
                        Corner::Extra(self.extra.len()),
                        given[0],
                        given[1],
                        given[2],
                    ]);
                }
                if cost.is_finite() && best.as_ref().is_none_or(|b| cost < b.cost) {
                    let mut extra = self.extra.clone();
                    extra.push((middle, None));
                    best = Some(TileFill { cost, quads, extra });
                }
            }
        }
        best
    }
}
