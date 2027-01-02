//! The Spiral's curve worked out from its settings (`spiral.rs`).
//!
//! - The center line is the Curve tool's own curve through the points
//!   ([`smooth_bezier`]), as cubic Bezier pieces, one per stretch.
//! - The coil goes round it in a frame that is carried along without turning
//!   about the line, so the number of turns is exact on a bent line too.
//! - Turns along a stretch are a rational quadratic: it gives the exact count
//!   at the rings, never runs backwards, and cut in two it is still one.
//! - The radius is a cubic held between the two rings' own radii.
//!
//! Places along a stretch are shares of its length, 0 to 1.
use super::spiral::{AFTER, BEFORE, Carry, SpiralOptions};
use crate::Result;
use crate::curves::smooth_bezier;
use glam::{DQuat, DVec3};
use std::f64::consts::TAU;

/// Pieces a stretch's length and frames are worked out in.
const NODES: usize = 64;
/// A stretch between two points on one spot counts as this long (metres), so
/// its turns and radius still have something to go along.
const LEAST_LENGTH: f64 = 1e-9;
/// A curve is drawn with at least this many pieces, however few turns it has.
const LEAST_PIECES: f64 = 16.;
/// The last point joins the end when it is nearer to it than this share of
/// the gap before it, and less than [`LAST_TURN`] of a step round.
const LAST_GAP: f64 = 0.3;
const LAST_TURN: f64 = 0.05;
/// Halvings that find where a number of turns is reached: to the last digit.
const HALVINGS: usize = 52;
/// Bias 1 makes the turns this many times denser at its ring.
const BIAS_FACTOR: f64 = 4.;
/// Gauss-Legendre places and weights for the length of a piece.
const GAUSS: [(f64, f64); 5] = [
    (0., 0.568_888_888_888_888_9),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_47),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_08),
    (0.906_179_845_938_664, 0.236_926_885_056_189_08),
];

/// A place on the center line: where, the way the line goes, and the zero
/// angle there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingPlace {
    pub at: DVec3,
    pub along: DVec3,
    /// Square to `along`, one long.
    pub side: DVec3,
}
impl RingPlace {
    /// The way out at `angle` (radians) round the line.
    pub fn out(&self, angle: f64) -> DVec3 {
        self.side * angle.cos() + self.along.cross(self.side) * angle.sin()
    }
    /// Carried to another place on the line without turning about it
    /// (double reflection).
    fn carried(&self, at: DVec3, along: DVec3) -> Self {
        let mirrored = |v: DVec3, plane: DVec3| {
            let square = plane.length_squared();
            if square > f64::MIN_POSITIVE {
                v - plane * (2. * plane.dot(v) / square)
            } else {
                v
            }
        };
        let step = at - self.at;
        let side = if step.length_squared() > LEAST_LENGTH * LEAST_LENGTH {
            let half = mirrored(self.along, step);
            mirrored(mirrored(self.side, step), along - half)
        } else {
            DQuat::from_rotation_arc(self.along, along) * self.side
        };
        // Rounding must not pile up over thousands of pieces.
        let side = side - along * side.dot(along);
        Self {
            at,
            along,
            side: side.try_normalize().unwrap_or(self.side),
        }
    }
}

/// What a ring's two sides come to, once Easing, Bias and the ring's
/// [`Carry`] are in.
#[derive(Clone, Copy, Debug, Default)]
struct Joint {
    /// Turns per length before and after.
    pace: [f64; 2],
    /// Radius per length before and after.
    widen: [f64; 2],
}

#[derive(Clone, Debug)]
struct Stretch {
    /// The center line as a cubic Bezier.
    line: [DVec3; 4],
    /// Lengths from the stretch's start to each of its nodes, which are
    /// evenly spaced in the Bezier's own parameter.
    lengths: Vec<f64>,
    places: Vec<RingPlace>,
    length: f64,
    /// The spiral's length and turns up to here.
    from: f64,
    turns_from: f64,
    turns: f64,
    pace: [f64; 2],
    weight: f64,
    radius: [f64; 2],
    widen: [f64; 2],
}

fn bezier(p: &[DVec3; 4], t: f64) -> DVec3 {
    let u = 1. - t;
    p[0] * (u * u * u) + p[1] * (3. * u * u * t) + p[2] * (3. * u * t * t) + p[3] * (t * t * t)
}
fn bezier_speed(p: &[DVec3; 4], t: f64) -> DVec3 {
    let u = 1. - t;
    ((p[1] - p[0]) * (u * u) + (p[2] - p[1]) * (2. * u * t) + (p[3] - p[2]) * (t * t)) * 3.
}
fn bezier_length(p: &[DVec3; 4], from: f64, to: f64) -> f64 {
    let (middle, half) = ((from + to) / 2., (to - from) / 2.);
    let at = |(x, w): &(f64, f64)| w * bezier_speed(p, middle + half * x).length();
    half * GAUSS.iter().map(at).sum::<f64>()
}

impl Stretch {
    /// The Bezier's parameter at `share` of the length.
    fn parameter(&self, share: f64) -> f64 {
        let whole = self.lengths[NODES];
        if whole <= 0. {
            return share;
        }
        let want = share.clamp(0., 1.) * whole;
        let node = self.node(want);
        let (from, to) = (self.lengths[node], self.lengths[node + 1]);
        let start = node as f64 / NODES as f64;
        let mut t = start + (want - from) / (to - from).max(f64::MIN_POSITIVE) / NODES as f64;
        for _ in 0..3 {
            let speed = bezier_speed(&self.line, t).length();
            if speed <= 0. {
                break;
            }
            t -= (from + bezier_length(&self.line, start, t) - want) / speed;
            t = t.clamp(start, start + 1. / NODES as f64);
        }
        t
    }
    /// The last node at or before `length`, never the end.
    fn node(&self, length: f64) -> usize {
        let after = self.lengths.partition_point(|&l| l <= length);
        after.saturating_sub(1).min(NODES - 1)
    }
    fn place(&self, share: f64) -> RingPlace {
        let t = self.parameter(share);
        let node = self.node(share.clamp(0., 1.) * self.lengths[NODES]);
        let near = &self.places[node];
        let along = bezier_speed(&self.line, t)
            .try_normalize()
            .unwrap_or(near.along);
        near.carried(bezier(&self.line, t), along)
    }

    /// Turns as a fraction: top, bottom and the slopes of both, per share.
    fn turns_parts(&self, u: f64) -> [f64; 4] {
        let [a, b] = self.pace.map(|p| p * self.length);
        let (w, d, v) = (self.weight, self.turns, 1. - u);
        let m = (a + b * w) / (2. * d);
        [
            a * u * v + w * d * u * u,
            v * v + 2. * m * u * v + w * u * u,
            a * (1. - 2. * u) + 2. * w * d * u,
            -2. * v + 2. * m * (1. - 2. * u) + 2. * w * u,
        ]
    }
    /// Turns from the stretch's start.
    fn turns_at(&self, u: f64) -> f64 {
        if self.turns <= 0. {
            return 0.;
        }
        let [top, bottom, ..] = self.turns_parts(u);
        (top / bottom).clamp(0., self.turns)
    }
    /// Turns per length.
    fn pace_at(&self, u: f64) -> f64 {
        if self.turns <= 0. {
            return 0.;
        }
        let [top, bottom, top_slope, bottom_slope] = self.turns_parts(u);
        (top_slope * bottom - top * bottom_slope) / (bottom * bottom) / self.length
    }
    /// The share where `turns` from the start are done.
    fn share_of_turns(&self, turns: f64) -> f64 {
        let (mut low, mut high) = (0., 1.);
        for _ in 0..HALVINGS {
            let middle = (low + high) / 2.;
            if self.turns_at(middle) < turns {
                low = middle;
            } else {
                high = middle;
            }
        }
        high
    }

    fn radius_at(&self, u: f64) -> f64 {
        let [r, s] = self.radius;
        let [m, n] = self.widen.map(|w| w * self.length);
        let (u2, u3) = (u * u, u * u * u);
        let wide = r * (2. * u3 - 3. * u2 + 1.)
            + m * (u3 - 2. * u2 + u)
            + s * (3. * u2 - 2. * u3)
            + n * (u3 - u2);
        wide.clamp(r.min(s), r.max(s))
    }
    /// Radius per length.
    fn widen_at(&self, u: f64) -> f64 {
        let [r, s] = self.radius;
        let [m, n] = self.widen.map(|w| w * self.length);
        let per_share = (r - s) * (6. * u * u - 6. * u)
            + m * (3. * u * u - 4. * u + 1.)
            + n * (3. * u * u - 2. * u);
        per_share / self.length
    }
}

/// The Curve tool's curve through `points`, a Bezier piece per stretch. Two
/// points on one spot have nothing between them, and the curve runs on as if
/// they were one.
fn center_line(points: &[DVec3]) -> Vec<[DVec3; 4]> {
    let apart = |a: DVec3, b: DVec3| a.distance(b) > LEAST_LENGTH;
    let mut distinct = vec![points[0]];
    for &p in &points[1..] {
        if apart(distinct[distinct.len() - 1], p) {
            distinct.push(p);
        }
    }
    let smooth = smooth_bezier(&distinct, false);
    let mut piece = 0;
    (points.windows(2))
        .map(|p| {
            let (a, b) = (p[0], p[1]);
            // Measured from the last point that counted, as above.
            if piece + 1 >= distinct.len() || distinct[piece + 1] != b {
                return [a, a, b, b];
            }
            piece += 1;
            match &smooth {
                Some(s) => {
                    let s = &s[(piece - 1) * 3..];
                    [a, s[1], s[2], b]
                }
                None => [a, a.lerp(b, 1. / 3.), a.lerp(b, 2. / 3.), b],
            }
        })
        .collect()
}

/// `lines` with each ring's [`Carry`] in.
fn carried_line(o: &SpiralOptions, mut lines: Vec<[DVec3; 4]>) -> Vec<[DVec3; 4]> {
    for (i, ring) in o.rings.iter().enumerate() {
        let Carry { lean, reach, .. } = ring.carry;
        if i > 0 {
            let p = &mut lines[i - 1];
            p[2] = p[3] + lean * (p[2] - p[3]) * reach[BEFORE];
        }
        if let Some(p) = lines.get_mut(i) {
            p[1] = p[0] + lean * (p[1] - p[0]) * reach[AFTER];
        }
    }
    lines
}

/// What Easing and Bias alone make of each ring's two sides.
fn plain_joints(o: &SpiralOptions, lengths: &[f64]) -> Vec<Joint> {
    let last = o.last();
    let pace = |i: usize| o.rings[i].turns / lengths[i];
    let widen = |i: usize| (o.rings[i + 1].radius - o.rings[i].radius) / lengths[i];
    (0..=last)
        .map(|i| {
            // An end ring's missing side is the same as its other one.
            let sides = [i.saturating_sub(1), i.min(last - 1)];
            let [p, q] = sides.map(pace);
            let [v, w] = sides.map(widen);
            let eased = |own: f64, both: f64| own + (both - own) * o.easing;
            let even = if p + q > 0. { 2. * p * q / (p + q) } else { 0. };
            let crowd = BIAS_FACTOR.powf(o.rings[i].bias);
            // A cubic with these slopes stays between its rings' radii.
            let round = if i == 0 || i == last {
                v
            } else if v * w > 0. {
                let (g, h) = (lengths[i - 1], lengths[i]);
                let (a, b) = (2. * h + g, h + 2. * g);
                (a + b) / (a / v + b / w)
            } else {
                0.
            };
            Joint {
                pace: [eased(p, even) * crowd, eased(q, even) * crowd],
                widen: [eased(v, round), eased(w, round)],
            }
        })
        .collect()
}

/// The two sides of a stretch with even coils and a straight run of radius.
fn even_joint(turns: f64, radii: [f64; 2], length: f64) -> Joint {
    Joint {
        pace: [turns / length; 2],
        widen: [(radii[1] - radii[0]) / length; 2],
    }
}

/// How long each stretch of the center line of `o` is. It has to have two
/// rings; its turns and radii don't matter.
pub(super) fn line_lengths(o: &SpiralOptions) -> Vec<f64> {
    let points: Vec<DVec3> = o.rings.iter().map(|r| r.at).collect();
    let lines = carried_line(o, center_line(&points));
    lines.iter().map(|l| node_lengths(l)[NODES]).collect()
}

/// The measured center line: node lengths for each stretch.
fn node_lengths(line: &[DVec3; 4]) -> Vec<f64> {
    let mut total = 0.;
    let mut lengths = vec![0.];
    for i in 0..NODES {
        let at = |i: usize| i as f64 / NODES as f64;
        total += bezier_length(line, at(i), at(i + 1));
        lengths.push(total);
    }
    lengths
}

#[derive(Clone, Debug)]
pub struct SpiralShape {
    stretches: Vec<Stretch>,
    sign: f64,
    /// Radians.
    start_angle: f64,
    flat: bool,
    points_per_turn: f64,
}

impl SpiralShape {
    /// `o` must be valid ([`SpiralOptions::shape`]).
    pub(super) fn new(o: &SpiralOptions) -> Self {
        let points: Vec<DVec3> = o.rings.iter().map(|r| r.at).collect();
        let lines = carried_line(o, center_line(&points));
        let nodes: Vec<Vec<f64>> = lines.iter().map(node_lengths).collect();
        let lengths: Vec<f64> = nodes.iter().map(|n| n[NODES].max(LEAST_LENGTH)).collect();
        let joints = plain_joints(o, &lengths);
        // The first way the line goes, past any points on one spot.
        let speeds = lines.iter().map(|l| bezier_speed(l, 0.));
        let first = speeds
            .filter_map(DVec3::try_normalize)
            .next()
            .unwrap_or(o.frame * DVec3::Z);
        let lean = DQuat::from_rotation_arc(o.frame * DVec3::Z, first);
        let mut place = RingPlace {
            at: points[0],
            along: first,
            side: lean * (o.frame * DVec3::X),
        };
        let (mut from, mut turns_from) = (0., 0.);
        let mut stretches = Vec::with_capacity(lines.len());
        for (i, (line, lengths_to)) in lines.into_iter().zip(nodes).enumerate() {
            let (ring, next) = (o.rings[i], o.rings[i + 1]);
            let places = (0..=NODES)
                .map(|n| {
                    let t = n as f64 / NODES as f64;
                    let along = bezier_speed(&line, t).try_normalize();
                    place = place.carried(bezier(&line, t), along.unwrap_or(place.along));
                    place
                })
                .collect();
            let (a, b) = (joints[i], joints[i + 1]);
            let eased = Joint {
                pace: [
                    a.pace[AFTER] * ring.carry.pace[AFTER],
                    b.pace[BEFORE] * next.carry.pace[BEFORE],
                ],
                widen: [
                    a.widen[AFTER] + ring.carry.widen[AFTER],
                    b.widen[BEFORE] + next.carry.widen[BEFORE],
                ],
            };
            let radius = [ring.radius, next.radius];
            let (Joint { pace, widen }, weight) = if o.by_spacing {
                (even_joint(ring.turns, radius, lengths[i]), 1.)
            } else {
                (eased, ring.carry.weight)
            };
            stretches.push(Stretch {
                line,
                lengths: lengths_to,
                places,
                length: lengths[i],
                from,
                turns_from,
                turns: ring.turns,
                pace,
                weight,
                radius,
                widen,
            });
            from += lengths[i];
            turns_from += ring.turns;
        }
        Self {
            stretches,
            sign: o.sign(),
            start_angle: o.start_angle.to_radians(),
            flat: o.flat,
            points_per_turn: f64::from(o.points_per_turn),
        }
    }

    /// How long each stretch of the center line is.
    pub fn lengths(&self) -> Vec<f64> {
        self.stretches.iter().map(|s| s.lengths[NODES]).collect()
    }

    /// Turns of stretch `index`.
    pub fn turns(&self, index: usize) -> f64 {
        self.stretches[index].turns
    }

    /// Where ring `index` is.
    pub fn ring(&self, index: usize) -> RingPlace {
        match self.stretches.get(index) {
            Some(s) => s.places[0],
            None => self.stretches[self.stretches.len() - 1].places[NODES],
        }
    }

    /// The center line between rings `index` and `index + 1`, at `share` of
    /// its length.
    pub fn line_at(&self, index: usize, share: f64) -> DVec3 {
        let s = &self.stretches[index];
        bezier(&s.line, s.parameter(share))
    }

    /// The coil at `share` of stretch `index`, and the turns done there.
    pub fn coil_at(&self, index: usize, share: f64) -> (DVec3, f64) {
        let (at, turns, _) = self.coil_outward(index, share);
        (at, turns)
    }

    /// The same, and which way is outward there.
    fn coil_outward(&self, index: usize, share: f64) -> (DVec3, f64, DVec3) {
        let s = &self.stretches[index];
        let place = s.place(share);
        let turns = s.turns_from + s.turns_at(share);
        let angle = self.start_angle + self.sign * TAU * turns;
        let way = place.out(angle);
        let at = place.at + way * s.radius_at(share);
        (self.flattened(at), turns, way)
    }

    /// `p`, on the first ring's plane when Flat is on.
    fn flattened(&self, p: DVec3) -> DVec3 {
        let first = &self.stretches[0].places[0];
        if self.flat {
            p - first.along * (p - first.at).dot(first.along)
        } else {
            p
        }
    }

    /// Where the curve's points are: (stretch, share), evenly round the coil
    /// from its start. They don't depend on how many rings there are, so an
    /// inserted ring changes none of them.
    fn sample_places(&self) -> Vec<(usize, f64)> {
        let last = &self.stretches[self.stretches.len() - 1];
        let whole = last.from + last.length;
        let steps = (last.turns_from + last.turns) * self.points_per_turn;
        let along = |&(i, share): &(usize, f64)| {
            let s = &self.stretches[i];
            s.from + s.length * share
        };
        let mut out = vec![(0, 0.)];
        let mut stretch = 0;
        for step in 1..=steps.floor() as usize {
            let turns = step as f64 / self.points_per_turn;
            while stretch + 1 < self.stretches.len()
                && self.stretches[stretch + 1].turns_from < turns
            {
                stretch += 1;
            }
            let s = &self.stretches[stretch];
            out.push((stretch, s.share_of_turns(turns - s.turns_from)));
        }
        // The end itself, instead of a point just before it.
        if let [.., before, near] = out[..]
            && steps - steps.floor() < LAST_TURN
            && whole - along(&near) <= LAST_GAP * (along(&near) - along(&before))
        {
            out.pop();
        }
        out.push((self.stretches.len() - 1, 1.));
        self.filled(out, whole / LEAST_PIECES, &along)
    }

    /// `places` with more between any two that are further than `most` apart
    /// along the line: a part with few turns still bends smoothly.
    fn filled(
        &self,
        places: Vec<(usize, f64)>,
        most: f64,
        along: &dyn Fn(&(usize, f64)) -> f64,
    ) -> Vec<(usize, f64)> {
        let mut out = vec![places[0]];
        for pair in places.windows(2) {
            let (a, b) = (along(&pair[0]), along(&pair[1]));
            let pieces = ((b - a) / most - 1e-9).ceil().max(1.) as usize;
            for piece in 1..pieces {
                let at = a + (b - a) * piece as f64 / pieces as f64;
                let after = self.stretches.partition_point(|s| s.from <= at);
                let i = after.saturating_sub(1);
                let s = &self.stretches[i];
                out.push((i, ((at - s.from) / s.length).clamp(0., 1.)));
            }
            out.push(pair[1]);
        }
        out
    }

    /// The finished curve's points.
    pub fn points(&self) -> Result<Vec<DVec3>> {
        Ok(self.points_outward()?.into_iter().map(|(p, _)| p).collect())
    }

    /// The finished curve's points, and which way is outward at each.
    pub fn points_outward(&self) -> Result<Vec<(DVec3, DVec3)>> {
        let mut out: Vec<(DVec3, DVec3)> = Vec::new();
        for (i, share) in self.sample_places() {
            let (p, _, way) = self.coil_outward(i, share);
            if out
                .last()
                .is_none_or(|(q, _)| q.distance(p) > LEAST_LENGTH * 1e-3)
            {
                out.push((p, way));
            }
        }
        if out.len() < 2 {
            let why = "The spiral has no size: give a ring a Radius or move a point";
            return Err(why.into());
        }
        Ok(out)
    }

    /// Whether coils run into each other: the line bends more tightly than
    /// the coil round it is wide.
    pub fn coils_collide(&self) -> bool {
        !self.flat
            && self.stretches.iter().any(|s| {
                (0..NODES).any(|n| {
                    let length = s.lengths[n + 1] - s.lengths[n];
                    let turn = s.places[n].along.angle_between(s.places[n + 1].along);
                    let middle = (s.lengths[n] + s.lengths[n + 1]) / 2. / s.length;
                    s.turns > 0. && length > LEAST_LENGTH && turn * s.radius_at(middle) > length
                })
            })
    }

    /// Everything a ring at `share` of stretch `index` needs.
    pub(super) fn cut(&self, index: usize, share: f64) -> Cut<'_> {
        let s = &self.stretches[index];
        let t = s.parameter(share);
        let p = &s.line;
        let (a, b, c) = (p[0].lerp(p[1], t), p[1].lerp(p[2], t), p[2].lerp(p[3], t));
        let (d, e) = (a.lerp(b, t), b.lerp(c, t));
        let at = d.lerp(e, t);
        let bottom = if s.turns > 0. {
            s.turns_parts(share)[1]
        } else {
            1.
        };
        Cut {
            shape: self,
            stretch: index,
            at,
            radius: s.radius_at(share),
            turns: s.turns_at(share),
            lines: [[p[0], a, d, at], [at, e, c, p[3]]],
            pace: s.pace_at(share),
            widen: s.widen_at(share),
            weights: [bottom, s.weight / bottom],
        }
    }
}

/// A stretch cut in two where a new ring goes.
pub(super) struct Cut<'a> {
    shape: &'a SpiralShape,
    stretch: usize,
    pub at: DVec3,
    pub radius: f64,
    /// Turns from the ring before.
    pub turns: f64,
    lines: [[DVec3; 4]; 2],
    pace: f64,
    widen: f64,
    weights: [f64; 2],
}

impl Cut<'_> {
    /// Gives the rings of `o`, which has the new one already, the [`Carry`]
    /// that makes its curve the one that was cut.
    pub fn carry_into(&self, o: &mut SpiralOptions) {
        let cut = self.stretch;
        let old = &self.shape.stretches;
        let joint = |s: &Stretch| (s.line, s.pace, s.widen, s.weight);
        let mut want: Vec<_> = old.iter().map(joint).collect();
        let (_, pace, widen, _) = want[cut];
        want[cut] = (
            self.lines[0],
            [pace[0], self.pace],
            [widen[0], self.widen],
            self.weights[0],
        );
        want.insert(
            cut + 1,
            (
                self.lines[1],
                [self.pace, pace[1]],
                [self.widen, widen[1]],
                self.weights[1],
            ),
        );
        for ring in &mut o.rings {
            ring.carry = Carry::default();
        }
        let points: Vec<DVec3> = o.rings.iter().map(|r| r.at).collect();
        let plain = center_line(&points);
        let length = |w: &(_, _, _, _)| node_lengths(&w.0)[NODES].max(LEAST_LENGTH);
        let lengths: Vec<f64> = want.iter().map(length).collect();
        let joints = plain_joints(o, &lengths);
        let last = o.last();
        for (i, ring) in o.rings.iter_mut().enumerate() {
            let c = &mut ring.carry;
            // The handle that leaves the ring on each side: wanted, plain.
            let before = (i > 0).then(|| {
                let back = |p: &[DVec3; 4]| p[2] - p[3];
                (back(&want[i - 1].0), back(&plain[i - 1]))
            });
            let after = (i < last).then(|| {
                let on = |p: &[DVec3; 4]| p[1] - p[0];
                (on(&want[i].0), on(&plain[i]))
            });
            for (side, handles) in [(BEFORE, before), (AFTER, after)] {
                let Some((want, plain)) = handles else {
                    continue;
                };
                c.reach[side] = factor(want.length(), plain.length());
                if let (Some(w), Some(p)) = (want.try_normalize(), plain.try_normalize()) {
                    c.lean = DQuat::from_rotation_arc(p, w).normalize();
                }
            }
            if i > 0 {
                let (_, pace, widen, _) = want[i - 1];
                c.pace[BEFORE] = factor(pace[1], joints[i].pace[BEFORE]);
                c.widen[BEFORE] = widen[1] - joints[i].widen[BEFORE];
            }
            if i < last {
                let (_, pace, widen, weight) = want[i];
                c.pace[AFTER] = factor(pace[0], joints[i].pace[AFTER]);
                c.widen[AFTER] = widen[0] - joints[i].widen[AFTER];
                c.weight = weight;
            }
        }
    }
}

/// What `plain` is multiplied by to give `want`.
fn factor(want: f64, plain: f64) -> f64 {
    if plain > 0. { want / plain } else { 1. }
}
