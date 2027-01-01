//! The seam as the strip sees it: the runs of edges between its fixed
//! points, their evenly spaced points, and the loops that go round each side
//! of it with the surface on their left.
use super::surface::{Side, Surface};
use crate::Result;
use glam::DVec3;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::{PI, TAU};

/// A seam bending more than this at a point has a corner there, which
/// keeps its place.
const CORNER_DEGREES: f64 = 30.;
/// Even points follow a curve in turns no bigger than this.
const TURN_DEGREES: f64 = 20.;
/// A run bending less than this in all is straight and needs no points
/// between its ends.
const STRAIGHT: f64 = 1e-3;
/// A seam bending more than this at a point all but turns back on itself.
const SPIKE_DEGREES: f64 = 170.;
const SPIKE: &str = "The seam has a needle-sharp point where the two shapes barely touch, so a strip can't go round it. Move the shapes so they overlap more or less, or select only part of the seam";
/// An even point this near one of the seam's own (as a share of the edge)
/// is that point.
const ON_POINT: f64 = 1e-6;

/// A point of the new seam.
#[derive(Clone, Copy, Debug)]
pub(super) struct SeamPoint {
    pub(super) pos: DVec3,
    /// The mesh's own point it is, if it is one.
    pub(super) old: Option<u32>,
}

/// A new seam point along a run: on edge `edge` of the run, `share` of the
/// way.
#[derive(Clone, Copy, Debug)]
struct Sample {
    id: usize,
    edge: usize,
    share: f64,
}

/// Seam edges end to end between two fixed points, or all the way round.
struct Run {
    points: Vec<u32>,
    samples: Vec<Sample>,
}

/// One stop on the way round a loop.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stop {
    /// The new seam point.
    pub(super) id: usize,
    pub(super) at: StopAt,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum StopAt {
    /// At a point of the mesh: the polygon corner the loop arrives at.
    Point { face: usize, corner: usize },
    /// Between the ends of this seam side.
    Along { side: Side },
}

/// The way round one side of the seam, the surface on its left. An open
/// loop starts and ends on the mesh's border.
pub(super) struct Loop {
    pub(super) stops: Vec<Stop>,
    pub(super) closed: bool,
}

/// The new seam: its points, its edges with the old edge each lies on, and
/// the loops round it.
pub(super) struct Seam {
    pub(super) points: Vec<SeamPoint>,
    pub(super) edges: Vec<((usize, usize), (u32, u32))>,
    pub(super) loops: Vec<Loop>,
    /// The usual distance between two of its points.
    pub(super) spacing: f64,
}

/// Which sides of the seam get a strip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OffsetCutSides {
    /// Both sides of the seam.
    #[default]
    Both,
    /// Only the side that goes round the outside of the cut; Flip swaps to
    /// the other.
    One,
}

pub(super) struct SeamOptions {
    pub(super) width: f64,
    pub(super) sides: OffsetCutSides,
    pub(super) flip: bool,
    pub(super) even: bool,
}

/// The polygon corners round a point from one of its sides to the next that
/// ends the walk: a seam edge or the border.
pub(super) struct Fan {
    /// `(polygon, corner, angle there)`, in the order the loop passes them.
    pub(super) steps: Vec<(usize, usize, f64)>,
    pub(super) angle: f64,
    /// The seam side the loop goes on along; `None` at the border.
    pub(super) next: Option<Side>,
}

/// The fan of polygons on the left of a loop at a point it reaches through
/// the side before `corner` of `face`.
pub(super) fn fan(s: &Surface<'_>, face: usize, corner: usize) -> Fan {
    let mut steps = Vec::new();
    let mut angle = 0.;
    let (mut f, mut c) = (face, corner);
    loop {
        let here = corner_angle(s, f, c);
        steps.push((f, c, here));
        angle += here;
        let side = (f, c);
        if s.is_seam(side) {
            return Fan {
                steps,
                angle,
                next: Some(side),
            };
        }
        match s.mate(side) {
            Some((g, j)) if (g, (j + 1) % s.len(g)) != (face, corner) => {
                (f, c) = (g, (j + 1) % s.len(g));
            }
            _ => {
                return Fan {
                    steps,
                    angle,
                    next: None,
                };
            }
        }
    }
}

/// The inside angle of a polygon at one corner (0 to a full turn).
fn corner_angle(s: &Surface<'_>, face: usize, corner: usize) -> f64 {
    let Some(flat) = s.flat(face) else {
        return 0.;
    };
    let p = &flat.corners;
    let n = p.len();
    let next = p[(corner + 1) % n] - p[corner];
    let before = p[(corner + n - 1) % n] - p[corner];
    let angle = next.perp_dot(before).atan2(next.dot(before));
    if angle < 0. { angle + TAU } else { angle }
}

impl Seam {
    pub(super) fn new(s: &Surface<'_>, edges: &[(u32, u32)], o: &SeamOptions) -> Result<Self> {
        let neighbours = neighbours(edges);
        let halves = half_edges(s, edges)?;
        no_spikes(s, edges)?;
        let fixed = fixed_points(s, &neighbours);
        let mut points = Vec::new();
        let mut ids: HashMap<u32, usize> = HashMap::new();
        let mut runs = runs(&neighbours, &fixed);
        // A strip on one side leaves the other side's polygons, and with
        // them the seam's points, as they are.
        let even = o.even && o.sides == OffsetCutSides::Both;
        for run in &mut runs {
            run.samples = samples(s, run, o.width, even, &mut points, &mut ids);
        }
        let mut new_edges = Vec::new();
        let mut longest = 0f64;
        for run in &runs {
            for w in run.samples.windows(2) {
                let old = old_edge(run, w[0], w[1]);
                new_edges.push(((w[0].id, w[1].id), old));
                longest = longest.max(points[w[0].id].pos.distance(points[w[1].id].pos));
            }
        }
        let total: f64 = (new_edges.iter())
            .map(|&((a, b), _)| points[a].pos.distance(points[b].pos))
            .sum();
        let spacing = (total / new_edges.len().max(1) as f64).min(longest);
        let ways = ways_round(s, edges, &halves);
        let ways = match o.sides {
            OffsetCutSides::Both => ways,
            OffsetCutSides::One => one_side(s, ways, &neighbours, o.flip)?,
        };
        let loops = ways.iter().map(|w| stops(s, w, &runs)).collect();
        Ok(Self {
            points,
            edges: new_edges,
            loops,
            spacing,
        })
    }
}

type Neighbours = BTreeMap<u32, Vec<u32>>;

fn neighbours(edges: &[(u32, u32)]) -> Neighbours {
    let mut at = Neighbours::new();
    for &(a, b) in edges {
        at.entry(a).or_default().push(b);
        at.entry(b).or_default().push(a);
    }
    at
}

/// The polygon side running each way along every seam edge.
pub(super) fn half_edges(
    s: &Surface<'_>,
    edges: &[(u32, u32)],
) -> Result<HashMap<(u32, u32), Side>> {
    let mut halves = HashMap::new();
    for &(a, b) in edges {
        let mut found = 0;
        for &f in s.around.of(a) {
            let f = f as usize;
            if s.mesh.is_polyline(f) {
                continue;
            }
            for i in 0..s.len(f) {
                let ends = s.ends((f, i));
                if ends == (a, b) || ends == (b, a) {
                    found += usize::from(halves.insert(ends, (f, i)).is_none());
                }
            }
        }
        let shared = halves.get(&(a, b)).is_some_and(|&h| s.mate(h).is_some());
        if found != 2 || !shared {
            return Err("Offset Cut needs edges with a polygon on each side".into());
        }
        if [(a, b), (b, a)]
            .iter()
            .any(|h| s.flat(halves[h].0).is_none())
        {
            return Err("A polygon beside the seam has no area".into());
        }
    }
    Ok(halves)
}

/// Shapes that barely touch leave a seam with a needle-sharp point, where
/// neither a strip nor a bevel has anywhere to go.
pub(super) fn no_spikes(s: &Surface<'_>, edges: &[(u32, u32)]) -> Result<()> {
    let back = SPIKE_DEGREES.to_radians().cos();
    let spike = neighbours(edges).iter().any(|(&p, next)| {
        let [a, b] = next[..] else {
            return false;
        };
        let (from, to) = (s.point(p) - s.point(a), s.point(b) - s.point(p));
        from.normalize_or_zero().dot(to.normalize_or_zero()) < back
    });
    if spike {
        return Err(SPIKE.into());
    }
    Ok(())
}

/// The seam points that keep their place: where it ends, branches, bends
/// sharply or meets a line the strip may not cross.
fn fixed_points(s: &Surface<'_>, at: &Neighbours) -> HashSet<u32> {
    let straight = CORNER_DEGREES.to_radians().cos();
    let fixed = |(&p, next): (&u32, &Vec<u32>)| {
        let [a, b] = next[..] else {
            return true;
        };
        let (from, to) = (s.point(p) - s.point(a), s.point(b) - s.point(p));
        if from.normalize_or_zero().dot(to.normalize_or_zero()) < straight {
            return true;
        }
        s.around.of(p).iter().any(|&f| {
            let f = f as usize;
            let n = s.len(f);
            !s.mesh.is_polyline(f)
                && (0..n)
                    .filter(|&c| s.mesh.faces[f].vertices[c] == p)
                    .flat_map(|c| [(f, c), (f, (c + n - 1) % n)])
                    .any(|side| !s.is_seam(side) && s.is_kept(side))
        })
    };
    at.iter().filter(|&e| fixed(e)).map(|(&p, _)| p).collect()
}

/// The seam cut into runs at its fixed points.
fn runs(at: &Neighbours, fixed: &HashSet<u32>) -> Vec<Run> {
    let mut used: HashSet<(u32, u32)> = HashSet::new();
    let mut runs = Vec::new();
    let mut starts: Vec<u32> = at.keys().copied().filter(|p| fixed.contains(p)).collect();
    // Then what goes round without a fixed point, from its lowest one.
    starts.extend(at.keys().copied().filter(|p| !fixed.contains(p)));
    for start in starts {
        for &first in &at[&start] {
            if used.contains(&(start, first)) {
                continue;
            }
            let mut points = vec![start, first];
            loop {
                let n = points.len();
                let (before, here) = (points[n - 2], points[n - 1]);
                used.insert((before, here));
                used.insert((here, before));
                if here == start || fixed.contains(&here) {
                    break;
                }
                let next = at[&here].iter().find(|&&p| p != before);
                points.push(*next.expect("an unfixed seam point has two neighbours"));
            }
            runs.push(Run {
                points,
                samples: Vec::new(),
            });
        }
    }
    runs
}

/// The run's new points: its own, or with `even` spaced along it.
fn samples(
    s: &Surface<'_>,
    run: &Run,
    width: f64,
    even: bool,
    points: &mut Vec<SeamPoint>,
    ids: &mut HashMap<u32, usize>,
) -> Vec<Sample> {
    let at: Vec<DVec3> = run.points.iter().map(|&p| s.point(p)).collect();
    let mut own = |v: u32, points: &mut Vec<SeamPoint>| {
        *ids.entry(v).or_insert_with(|| {
            points.push(SeamPoint {
                pos: s.point(v),
                old: Some(v),
            });
            points.len() - 1
        })
    };
    let last = at.len() - 1;
    let ending = |id| Sample {
        id,
        edge: last - 1,
        share: 1.,
    };
    if !even {
        let mut out: Vec<Sample> = (0..last)
            .map(|k| Sample {
                id: own(run.points[k], points),
                edge: k,
                share: 0.,
            })
            .collect();
        out.push(ending(own(run.points[last], points)));
        return out;
    }
    let mut along = vec![0.];
    for w in at.windows(2) {
        along.push(along[along.len() - 1] + w[0].distance(w[1]));
    }
    let length = along[last];
    let round = run.points[0] == run.points[last];
    let count = even_count(&at, length, width, round);
    let mut out = Vec::with_capacity(count + 1);
    let mut edge = 0;
    for i in 0..count {
        let want = length * i as f64 / count as f64;
        while edge + 1 < last && along[edge + 1] <= want {
            edge += 1;
        }
        let share = (want - along[edge]) / (along[edge + 1] - along[edge]).max(f64::MIN_POSITIVE);
        let (id, edge, share) = if share < ON_POINT {
            (own(run.points[edge], points), edge, 0.)
        } else if share > 1. - ON_POINT {
            (own(run.points[edge + 1], points), edge, 1.)
        } else {
            points.push(SeamPoint {
                pos: at[edge].lerp(at[edge + 1], share),
                old: None,
            });
            (points.len() - 1, edge, share)
        };
        out.push(Sample { id, edge, share });
    }
    out.push(ending(own(run.points[last], points)));
    out
}

/// How many even steps a run is cut into.
fn even_count(at: &[DVec3], length: f64, width: f64, round: bool) -> usize {
    let turns = at.windows(3).map(|w| {
        let (a, b) = (w[1] - w[0], w[2] - w[1]);
        a.normalize_or_zero()
            .dot(b.normalize_or_zero())
            .clamp(-1., 1.)
            .acos()
    });
    let turn: f64 = turns.sum();
    if turn < STRAIGHT && !round {
        return 1;
    }
    // No denser than the seam's own points, nor than the strip is wide.
    let step = (width / 2.).max(length / (at.len() - 1) as f64);
    let least = if round { 3 } else { 1 };
    ((length / step).round() as usize)
        .max((turn / TURN_DEGREES.to_radians()).ceil() as usize)
        .max(least)
}

/// The old seam edge the new edge between two samples lies on, by its
/// middle.
fn old_edge(run: &Run, a: Sample, b: Sample) -> (u32, u32) {
    let middle = (a.edge as f64 + a.share + b.edge as f64 + b.share) / 2.;
    let edge = (middle.floor() as usize).min(run.points.len() - 2);
    crate::topology::edge_key(run.points[edge], run.points[edge + 1])
}

/// The seam sides a loop goes along, in order.
struct Way {
    sides: Vec<Side>,
    /// Where an open one starts: the polygon corner on the border.
    start: Option<(usize, usize)>,
}

fn ways_round(
    s: &Surface<'_>,
    edges: &[(u32, u32)],
    halves: &HashMap<(u32, u32), Side>,
) -> Vec<Way> {
    let all: Vec<Side> = (edges.iter())
        .flat_map(|&(a, b)| [halves[&(a, b)], halves[&(b, a)]])
        .collect();
    let mut seen: HashSet<Side> = HashSet::new();
    let mut ways = Vec::new();
    let open = all
        .iter()
        .filter_map(|&h| border_start(s, h).map(|at| (h, Some(at))));
    let starts: Vec<_> = open.chain(all.iter().map(|&h| (h, None))).collect();
    for (first, start) in starts {
        if seen.contains(&first) {
            continue;
        }
        let mut sides = Vec::new();
        let mut side = first;
        while seen.insert(side) {
            sides.push(side);
            let (f, i) = side;
            match fan(s, f, (i + 1) % s.len(f)).next {
                Some(next) => side = next,
                None => break,
            }
        }
        ways.push(Way { sides, start });
    }
    ways
}

/// For a seam side that starts at the mesh's border: the polygon corner
/// there, reached along the border.
fn border_start(s: &Surface<'_>, side: Side) -> Option<(usize, usize)> {
    let (mut f, mut c) = side;
    loop {
        let before = (f, (c + s.len(f) - 1) % s.len(f));
        if s.is_seam(before) {
            return None;
        }
        match s.mate(before) {
            None => return Some((f, c)),
            Some(mate) if mate == side => return None,
            Some(mate) => (f, c) = mate,
        }
    }
}

/// The loops on one side only: of the two along each piece of seam, the one
/// that turns round the outside, or with `flip` the other.
fn one_side(s: &Surface<'_>, ways: Vec<Way>, at: &Neighbours, flip: bool) -> Result<Vec<Way>> {
    if at.values().any(|n| n.len() > 2) {
        return Err("Where three seams meet, Offset Cut needs Both Sides".into());
    }
    // How far each loop turns away from its own surface.
    let mut pairs: BTreeMap<(u32, u32), Vec<(f64, Way)>> = BTreeMap::new();
    for way in ways {
        let turn: f64 = (way.sides.iter())
            .map(|&(f, i)| fan(s, f, (i + 1) % s.len(f)).angle - PI)
            .sum();
        let lowest = way.sides.iter().map(|&h| s.key(h)).min();
        pairs
            .entry(lowest.unwrap_or_default())
            .or_default()
            .push((turn, way));
    }
    let mut out = Vec::new();
    for mut pair in pairs.into_values() {
        pair.sort_by(|a, b| b.0.total_cmp(&a.0));
        let pick = usize::from(flip).min(pair.len() - 1);
        out.push(pair.swap_remove(pick).1);
    }
    Ok(out)
}

/// The stops on one way round: each run's new points in turn.
fn stops(s: &Surface<'_>, way: &Way, runs: &[Run]) -> Loop {
    // The run and place in it that starts with each directed seam edge.
    let mut found: HashMap<(u32, u32), (usize, bool)> = HashMap::new();
    for (r, run) in runs.iter().enumerate() {
        let p = &run.points;
        let n = p.len();
        found.insert((p[0], p[1]), (r, true));
        found.insert((p[n - 1], p[n - 2]), (r, false));
    }
    let n = way.sides.len();
    // A closed loop is started where a run starts.
    let first = (0..n)
        .find(|&k| found.contains_key(&s.ends(way.sides[k])))
        .unwrap_or(0);
    let mut out: Vec<Stop> = Vec::new();
    let mut k = 0;
    while k < n {
        let side = |j: usize| way.sides[(first + j) % n];
        let (r, forward) = found[&s.ends(side(k))];
        let run = &runs[r];
        let edges = run.points.len() - 1;
        let samples: Vec<Sample> = if forward {
            run.samples.clone()
        } else {
            let turned = |x: &Sample| Sample {
                id: x.id,
                edge: edges - 1 - x.edge,
                share: 1. - x.share,
            };
            run.samples.iter().rev().map(turned).collect()
        };
        // The first is the last of the run before; an open loop's own first
        // stands on the border.
        if k == 0
            && let Some((face, corner)) = way.start
        {
            let at = StopAt::Point { face, corner };
            out.push(Stop {
                id: samples[0].id,
                at,
            });
        }
        for x in &samples[1..] {
            let at = if x.share <= 0. || x.share >= 1. {
                let edge = if x.share <= 0. { x.edge - 1 } else { x.edge };
                let (face, i) = side(k + edge);
                let corner = (i + 1) % s.len(face);
                StopAt::Point { face, corner }
            } else {
                let side = side(k + x.edge);
                StopAt::Along { side }
            };
            out.push(Stop { id: x.id, at });
        }
        k += edges;
    }
    Loop {
        stops: out,
        closed: way.start.is_none(),
    }
}
