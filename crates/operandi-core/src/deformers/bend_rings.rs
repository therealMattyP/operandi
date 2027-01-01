//! DForm's rings (Jason, 2026-12-30): size and twist at places along the
//! box, blended in between. One ring sits on each end of the box and more
//! can go anywhere between them, so two rings taper, a third bulges. The
//! ones between can also turn the way the bend leans from there on.
//!
//! A ring's place is its share of the box's length, so the rings follow the
//! box when it is made longer or fitted again. Size and twist act round the
//! box's middle line and keep each point at its height; the bend comes after
//! (`bend_box.rs`, `bend_curve.rs`).
use crate::Result;
use glam::DVec3;

/// Rings closer than this (a share of the box's length) would be one ring.
pub const MIN_RING_GAP: f64 = 1e-3;
/// The most rings the Count field makes.
pub const MOST_RINGS: usize = 100;
/// Why a row or button about the rings is greyed.
pub const TOO_MANY_RINGS: &str = "There is no room for another ring";
pub const END_RING_STAYS: &str = "The rings on the box's ends stay there";
pub const FAR_RING_BEND: &str = "Nothing bends past this ring; pick the one before it";
pub const END_RING_TURN: &str =
    "Only a ring between the ends turns the bend; Direction above turns all of it";
pub const MIDDLE_FALLOFF: &str =
    "Only the bottom and the top ring have a falloff: how softly the bend starts and stops";

/// How far round a ring two amounts of bend blend, as a share of the way to
/// its nearer neighbour: half of every stretch bends by its own amount.
const BEND_BLEND: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BendRing {
    /// 0 at the box's bottom to 1 at its top.
    pub at: f64,
    /// How wide the mesh is here; 1 leaves it as it was.
    pub size: f64,
    /// Degrees the mesh turns here round the box's Axis.
    pub twist: f64,
    /// Degrees the bend's Direction turns here, against the part before it.
    /// Only the rings between the ends use it.
    #[serde(default)]
    pub turn: f64,
    /// How gradually the bend starts or stops here, 0 to 1: the share of the
    /// box over which it goes from nothing to full. Only the rings on the
    /// ends use it.
    #[serde(default)]
    pub falloff: f64,
    /// Its number, kept while other rings come and go: a Mesh Stack step's
    /// ring values are keyed by it.
    #[serde(default)]
    pub id: u32,
    /// How tightly the bend curls from here to the next ring away from its
    /// start (Jason, 2026-12-30): 1 as Strength says, 0 straight, 2 twice as
    /// tightly. The ring at the far end has nothing left to bend.
    #[serde(default = "full_bend")]
    pub bend: f64,
}
fn full_bend() -> f64 {
    1.
}
impl BendRing {
    const fn plain(at: f64, id: u32) -> Self {
        Self {
            id,
            at,
            size: 1.,
            twist: 0.,
            turn: 0.,
            falloff: 0.,
            bend: 1.,
        }
    }
}

/// How size and twist go from one ring to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RingBlend {
    /// Rounded, without going past either ring's value.
    #[default]
    Smooth,
    Straight,
}

/// The rings, bottom to top. The first and the last sit on the box's ends.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BendRings {
    pub list: Vec<BendRing>,
    /// The ring the panel's Position, Size and Twist belong to.
    pub current: usize,
    pub blend: RingBlend,
    /// The highest [`BendRing::id`] given so far, so none is used twice.
    pub last_id: u32,
}
impl Default for BendRings {
    fn default() -> Self {
        Self {
            list: vec![BendRing::plain(0., 0), BendRing::plain(1., 1)],
            // The top one: sizing or twisting it is what a new bend needs
            // most, and the bottom one is where Direction is.
            current: 1,
            blend: RingBlend::Smooth,
            last_id: 1,
        }
    }
}

impl BendRings {
    pub fn validate(&self) -> Result<()> {
        let finite = |r: &BendRing| {
            [r.at, r.size, r.twist, r.turn, r.falloff, r.bend]
                .iter()
                .all(|v| v.is_finite())
        };
        if !self.list.iter().all(finite) {
            return Err("DForm ring values must be finite".into());
        }
        if self.list.iter().any(|r| r.size < 0.) {
            return Err("A ring's Size can't be less than 0".into());
        }
        if self.list.iter().any(|r| r.bend < 0.) {
            return Err("A ring's Bend can't be less than 0".into());
        }
        if self.list.iter().any(|r| !(0. ..=1.).contains(&r.falloff)) {
            return Err("A ring's Falloff goes from 0 % to 100 %".into());
        }
        let ends = (self.list.first(), self.list.last());
        if self.list.len() < 2
            || !matches!(ends, (Some(a), Some(b)) if a.at == 0. && b.at == 1.)
            || self.list.windows(2).any(|w| w[0].at >= w[1].at)
        {
            return Err("DForm needs a ring on each end of the box and the rest in order".into());
        }
        if self.current >= self.list.len() {
            return Err("DForm has no such ring".into());
        }
        Ok(())
    }

    /// The rings size and twist nothing.
    pub fn is_plain(&self) -> bool {
        self.list.iter().all(|r| r.size == 1. && r.twist == 0.)
    }

    pub fn is_end(&self, index: usize) -> bool {
        index == 0 || index + 1 >= self.list.len()
    }

    /// How tight the bend is at `share` of the box by the end rings'
    /// falloffs: 0 to 1, not yet evened out to the whole turn.
    pub(super) fn tightness(&self, share: f64) -> f64 {
        let ramp = |ring: &BendRing, past: f64| {
            if past >= ring.falloff {
                1.
            } else {
                past.max(0.) / ring.falloff
            }
        };
        let (first, last) = (&self.list[0], &self.list[self.list.len() - 1]);
        ramp(first, share) * ramp(last, 1. - share)
    }

    /// The share of the whole turn the bend has made by `share` of the box:
    /// `share` itself without falloffs.
    pub(super) fn turned_by(&self, share: f64) -> f64 {
        let (first, last) = (self.list[0].falloff, self.list[self.list.len() - 1].falloff);
        // Between the places where a ramp ends the tightness is at most a
        // square, for which Simpson's rule is exact.
        let mut ends = [0., first.min(1. - last), first.max(1. - last), 1.];
        ends.sort_by(f64::total_cmp);
        let up_to = |x: f64| -> f64 {
            let area = |w: &[f64]| {
                let (a, b) = (w[0].min(x), w[1].min(x));
                let at = |t: f64| self.tightness(a + (b - a) * t);
                (b - a) / 6. * (at(0.) + 4. * at(0.5) + at(1.))
            };
            ends.windows(2).map(area).sum()
        };
        up_to(share.clamp(0., 1.)) / up_to(1.)
    }

    /// How tightly the bend curls at `share`, as a share of the usual: each
    /// ring's Bend holds up to the next one. `from_top` says that the bend
    /// starts at the top, so a ring acts on the part below it. Round a ring
    /// the two sides blend, over [`BEND_BLEND`], whatever the
    /// amounts are, so changing one leaves the other parts as they were.
    pub(super) fn bend_at(&self, share: f64, from_top: bool) -> f64 {
        let list = &self.list;
        let own = |stretch: usize| list[stretch + usize::from(from_top)].bend;
        let last = list.len() - 2;
        let i = list.partition_point(|r| r.at <= share).clamp(1, last + 1) - 1;
        let blended = |ring: usize| {
            let gap = |a: usize, b: usize| list[b].at - list[a].at;
            let reach = gap(ring - 1, ring).min(gap(ring, ring + 1)) * BEND_BLEND;
            let past = (share - list[ring].at) / reach;
            (past.abs() < 1.).then(|| {
                let (before, after) = (own(ring - 1), own(ring));
                before + (after - before) * (past + 1.) / 2.
            })
        };
        (i.max(1)..=(i + 1).min(last))
            .find_map(blended)
            .unwrap_or_else(|| own(i))
    }

    /// Whether ring `index` turns the bend.
    pub(super) fn turns(&self, index: usize) -> bool {
        !self.is_end(index) && self.list[index].turn != 0.
    }

    /// How far round ring `index` its turn blends in, to each side: halfway
    /// to the next ring that turns, or to the end.
    pub(super) fn turn_reach(&self, index: usize) -> f64 {
        let at = self.list[index].at;
        let others = (0..self.list.len()).filter(|&i| i != index);
        let gaps = others
            .filter(|&i| self.is_end(i) || self.turns(i))
            .map(|i| (self.list[i].at - at).abs());
        gaps.fold(1., f64::min) / 2.
    }

    /// The current ring's values.
    pub fn picked(&self) -> BendRing {
        self.list[self.current.min(self.list.len() - 1)]
    }
    pub fn picked_mut(&mut self) -> &mut BendRing {
        let index = self.current.min(self.list.len() - 1);
        &mut self.list[index]
    }

    /// A new ring at `at`, current, with the size and twist the mesh has
    /// there already. The bend goes on through it as it did.
    pub fn add(&mut self, at: f64) -> Result<()> {
        if !at.is_finite() || self.list.iter().any(|r| (r.at - at).abs() < MIN_RING_GAP) {
            return Err("There is already a ring here".into());
        }
        if !(0. ..=1.).contains(&at) {
            return Err("A ring must be between the ends of the box".into());
        }
        let shape = RingShape::new(self);
        // At least 1: `at` is past the bottom ring.
        let index = self.list.partition_point(|r| r.at < at);
        // Rings from before they had numbers count too.
        self.last_id = self.list.iter().map(|r| r.id).fold(self.last_id, u32::max) + 1;
        let ring = BendRing {
            id: self.last_id,
            at,
            size: shape.size.value(at),
            twist: shape.twist.value(at),
            turn: 0.,
            falloff: 0.,
            bend: self.list[index - 1].bend,
        };
        self.list.insert(index, ring);
        self.current = index;
        Ok(())
    }

    /// The middle of the widest gap.
    pub(super) fn widest_gap(&self) -> f64 {
        let mut widest = (0., 0.5);
        for pair in self.list.windows(2) {
            let gap = pair[1].at - pair[0].at;
            // The first of equal gaps, whatever the rounding.
            if gap > widest.0 + MIN_RING_GAP {
                widest = (gap, (pair[0].at + pair[1].at) / 2.);
            }
        }
        widest.1
    }

    /// Takes the current ring out; the box's ends keep theirs.
    pub fn remove(&mut self) -> Result<()> {
        if self.is_end(self.current) {
            return Err("The rings on the box's ends stay".into());
        }
        self.list.remove(self.current);
        self.current -= 1;
        Ok(())
    }

    /// Takes rings out from the top down until `count` are left. The two on
    /// the ends always stay.
    pub(super) fn drop_to(&mut self, count: usize) {
        while self.list.len() > count {
            self.list.remove(self.list.len() - 2);
        }
        self.current = self.current.min(self.list.len() - 1);
    }

    /// Slides ring `index` along the box, as far as its neighbours. The
    /// rings on the ends stay there.
    pub fn slide(&mut self, index: usize, at: f64) {
        if self.is_end(index) {
            return;
        }
        let low = self.list[index - 1].at + MIN_RING_GAP;
        let high = self.list[index + 1].at - MIN_RING_GAP;
        if low <= high {
            self.list[index].at = at.clamp(low, high);
        }
    }
}

/// A value along the box: through every ring's, blended between them.
struct Blend {
    at: Vec<f64>,
    value: Vec<f64>,
    /// The slope at each ring; empty for a straight blend.
    slope: Vec<f64>,
}
impl Blend {
    fn new(rings: &BendRings, value: impl Fn(&BendRing) -> f64) -> Self {
        let at: Vec<f64> = rings.list.iter().map(|r| r.at).collect();
        let value: Vec<f64> = rings.list.iter().map(value).collect();
        let slope = match rings.blend {
            RingBlend::Smooth => slopes(&at, &value),
            RingBlend::Straight => Vec::new(),
        };
        Self { at, value, slope }
    }

    /// Past the ends the end ring's value holds.
    fn value(&self, x: f64) -> f64 {
        let last = self.at.len() - 1;
        let x = x.clamp(self.at[0], self.at[last]);
        let i = self.at.partition_point(|&a| a <= x).clamp(1, last) - 1;
        let gap = self.at[i + 1] - self.at[i];
        let t = (x - self.at[i]) / gap;
        let (a, b) = (self.value[i], self.value[i + 1]);
        if self.slope.is_empty() {
            return a + (b - a) * t;
        }
        let (u, bump) = (1. - t, t * (1. - t) * gap);
        a * (1. + 2. * t) * u * u
            + b * t * t * (3. - 2. * t)
            + bump * (u * self.slope[i] - t * self.slope[i + 1])
    }
}

/// Slopes for a smooth curve that never leaves the range of its two
/// neighbouring values (Fritsch and Carlson's monotone cubic, with weighted
/// harmonic means inside).
fn slopes(at: &[f64], value: &[f64]) -> Vec<f64> {
    let n = at.len();
    let gap: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
    let rise: Vec<f64> = (0..n - 1)
        .map(|i| (value[i + 1] - value[i]) / gap[i])
        .collect();
    if n == 2 {
        return vec![rise[0]; 2];
    }
    // One-sided at the ends, held to three times the end's own rise.
    let end = |g0: f64, g1: f64, r0: f64, r1: f64| {
        let slope = ((2. * g0 + g1) * r0 - g0 * r1) / (g0 + g1);
        if slope * r0 <= 0. {
            0.
        } else if r0 * r1 <= 0. && slope.abs() > 3. * r0.abs() {
            3. * r0
        } else {
            slope
        }
    };
    let mut slope = vec![0.; n];
    slope[0] = end(gap[0], gap[1], rise[0], rise[1]);
    slope[n - 1] = end(gap[n - 2], gap[n - 3], rise[n - 2], rise[n - 3]);
    for i in 1..n - 1 {
        if rise[i - 1] * rise[i] > 0. {
            let before = 2. * gap[i] + gap[i - 1];
            let after = gap[i] + 2. * gap[i - 1];
            slope[i] = (before + after) / (before / rise[i - 1] + after / rise[i]);
        }
    }
    slope
}

/// How much of the current ring's size and twist shows at each share of the
/// box: the blend of a ring at 1 with every other one at 0.
pub(super) struct RingReach(Blend);
impl RingReach {
    pub fn new(rings: &BendRings) -> Self {
        let current = rings.list.get(rings.current).map(|r| r.at);
        Self(Blend::new(rings, |r| {
            f64::from(u8::from(Some(r.at) == current))
        }))
    }
    pub fn value(&self, share: f64) -> f64 {
        self.0.value(share).clamp(0., 1.)
    }
}

/// The rings ready to move many points.
pub(super) struct RingShape {
    size: Blend,
    twist: Blend,
}
impl RingShape {
    pub fn new(rings: &BendRings) -> Self {
        Self {
            size: Blend::new(rings, |r| r.size),
            twist: Blend::new(rings, |r| r.twist),
        }
    }

    /// Where `side`, a step straight out from the middle line at `share` of
    /// the box's length, goes round the unit Axis `up`.
    pub fn place(&self, share: f64, side: DVec3, up: DVec3) -> DVec3 {
        let (sin, cos) = self.twist.value(share).to_radians().sin_cos();
        (side * cos + up.cross(side) * sin) * self.size.value(share)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rings(values: &[(f64, f64)]) -> BendRings {
        BendRings {
            list: values
                .iter()
                .map(|&(at, size)| BendRing {
                    id: 0,
                    at,
                    size,
                    twist: 0.,
                    turn: 0.,
                    falloff: 0.,
                    bend: 1.,
                })
                .collect(),
            ..Default::default()
        }
    }
    fn size(r: &BendRings, x: f64) -> f64 {
        Blend::new(r, |r| r.size).value(x)
    }

    #[test]
    fn two_rings_blend_straight_and_hold_past_the_ends() {
        let mut r = rings(&[(0., 1.), (1., 0.)]);
        for blend in [RingBlend::Smooth, RingBlend::Straight] {
            r.blend = blend;
            for (x, want) in [(-2., 1.), (0., 1.), (0.25, 0.75), (1., 0.), (3., 0.)] {
                assert!((size(&r, x) - want).abs() < 1e-12, "{x}");
            }
        }
    }

    #[test]
    fn a_smooth_blend_goes_through_every_ring_and_never_past_one() {
        let sets: [&[(f64, f64)]; 4] = [
            &[(0., 1.), (0.5, 1.6), (1., 1.)],
            &[(0., 0.), (0.1, 3.), (0.15, 0.), (1., 0.2)],
            &[(0., 1.), (0.02, 1.1), (0.9, 0.), (0.95, 2.), (1., 2.)],
            &[(0., 2.), (0.3, 2.), (0.6, 0.5), (1., 0.)],
        ];
        for set in sets {
            let r = rings(set);
            for pair in set.windows(2) {
                assert!((size(&r, pair[0].0) - pair[0].1).abs() < 1e-12);
                let (lo, hi) = (pair[0].1.min(pair[1].1), pair[0].1.max(pair[1].1));
                for i in 0..=50 {
                    let x = pair[0].0 + (pair[1].0 - pair[0].0) * i as f64 / 50.;
                    let v = size(&r, x);
                    assert!(v >= lo - 1e-9 && v <= hi + 1e-9, "{set:?} at {x}: {v}");
                }
            }
        }
        // Rounder than straight lines, and level at the bulge.
        let bulge = rings(sets[0]);
        assert!(size(&bulge, 0.25) > 1.35);
        assert!((size(&bulge, 0.501) - 1.6).abs() < 1e-4);
    }

    #[test]
    fn falloffs_ramp_the_turn_from_each_end() {
        let mut r = rings(&[(0., 1.), (0.3, 1.), (1., 1.)]);
        for x in [0., 0.2, 1.] {
            assert!((r.turned_by(x) - x).abs() < 1e-12);
        }
        r.list[0].falloff = 1.;
        assert!((r.turned_by(0.5) - 0.25).abs() < 1e-12);
        r.list[2].falloff = 1.;
        assert!((r.turned_by(0.5) - 0.5).abs() < 1e-12);
        (r.list[0].falloff, r.list[2].falloff) = (0.7, 0.6);
        let mut sum = 0.;
        let whole: f64 = (0..10000)
            .map(|i| r.tightness((f64::from(i) + 0.5) / 1e4))
            .sum();
        for i in 0..10000 {
            sum += r.tightness((f64::from(i) + 0.5) / 1e4) / whole;
            let by = r.turned_by(f64::from(i + 1) / 1e4);
            assert!((by - sum).abs() < 1e-6, "{i}: {by} {sum}");
        }
        r.list[0].falloff = 1.1;
        assert!(r.validate().is_err());
    }

    #[test]
    fn rings_come_go_and_slide_in_order() {
        let mut r = rings(&[(0., 1.), (1., 3.)]);
        r.add(0.25).unwrap();
        assert_eq!((r.current, r.list.len()), (1, 3));
        assert!((r.picked().size - 1.5).abs() < 1e-12, "as wide as it was");
        assert!(r.add(0.25).is_err() && r.add(0.).is_err() && r.add(1.5).is_err());
        r.add(r.widest_gap()).unwrap();
        assert_eq!((r.current, r.picked().at), (2, 0.625));
        // Neighbours stop it; the ends don't move.
        r.slide(2, 0.);
        assert_eq!(r.list[2].at, 0.25 + MIN_RING_GAP);
        r.slide(3, 0.5);
        assert_eq!(r.list[3].at, 1.);
        r.validate().unwrap();
        r.remove().unwrap();
        r.remove().unwrap();
        assert_eq!((r.current, r.list.len()), (0, 2));
        assert!(r.remove().is_err());
        let mut o = crate::BendBoxOptions::default();
        o.set_ring_count(6).unwrap();
        r = o.rings;
        assert_eq!(r.list.len(), 6);
        r.validate().unwrap();
        r.current = 5;
        r.drop_to(2);
        assert_eq!((r.current, r.list.len()), (1, 2));
        r.validate().unwrap();
    }

    #[test]
    fn broken_rings_are_refused() {
        for bad in [
            rings(&[(0., 1.)]),
            rings(&[(0., 1.), (0.9, 1.)]),
            rings(&[(0., 1.), (0.6, 1.), (0.4, 1.), (1., 1.)]),
            rings(&[(0., 1.), (1., -0.1)]),
            rings(&[(0., f64::NAN), (1., 1.)]),
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
    }
}
