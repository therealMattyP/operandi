//! The Spiral (Jason, 2027-01-01; Operandi's own design): a coil round a
//! smooth center line, with a ring at each point that says how wide the coil
//! is there, how many turns it makes to the next ring and how tightly they
//! crowd the ring.
//!
//! This file holds the settings and the edits on them; `spiral_shape.rs`
//! works the curve out. Both the Spiral tool and the Spiral step of the Mesh
//! Stack (`meshops/meshop_spiral.rs`) use them, in the mesh's own space.
//!
//! A ring's values alone say how the curve runs near it. A ring put in the
//! middle of a stretch must leave the curve where it was, which those rules
//! alone can't do, so each ring also carries what it differs by ([`Carry`]).
//! The differences are relative, so a point that moves later takes the curve
//! along smoothly instead of making it jump.
use crate::Result;
use crate::curve_tools::spiral_shape::{SpiralShape, line_lengths};
use glam::{DMat3, DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// Turns between the first two rings of a new spiral.
pub const START_TURNS: f64 = 12.;
/// Radius of a new spiral, as a share of the distance between its first two
/// points.
pub const START_RADIUS_SHARE: f64 = 0.25;
/// Points per Turn of a new spiral.
pub const START_POINTS_PER_TURN: u32 = 12;
/// Fewer points than this don't go round.
pub const LEAST_POINTS_PER_TURN: u32 = 3;
pub const MOST_POINTS_PER_TURN: u32 = 1000;
/// The most points one spiral may make: a typing slip (12000000 turns) is
/// refused instead of filling the memory.
const MOST_POINTS: f64 = 1_000_000.;
/// The fewest rings a spiral has.
pub const FEWEST_RINGS: usize = 2;
/// The most: enough for any line, and a typing slip stays quick.
pub const MOST_RINGS: usize = 500;
pub const TWO_RINGS_STAY: &str = "A spiral needs at least two rings";
/// Why Turns is greyed on the last ring.
pub const LAST_RING_TURNS: &str = "Turns go from a ring to the next one, and this is the last ring";
/// Why Easing and Bias are greyed while the spiral winds by Spacing.
pub const EVEN_COILS: &str = "With Wind By on Spacing the coils are even, so this does nothing";
/// Why Turns can't be set then.
pub const SPACING_DECIDES: &str = "With Wind By on Spacing the turns follow from the Spacing";
/// The smallest Spacing (metres).
pub const LEAST_SPACING: f64 = 1e-6;
/// A stretch with fewer turns than this gets the spacing of this many: one
/// without any has no spacing of its own.
const LEAST_SPACED_TURNS: f64 = 0.01;
/// A direction nearer upright than this takes X for its zero angle.
const UPRIGHT: f64 = 0.9;

/// How a ring differs from what the rings' values alone give. Everything at
/// its default means no difference.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase", default)]
pub struct Carry {
    /// Turns the center line's direction at the ring.
    pub lean: DQuat,
    /// How far the center line keeps to that direction before the ring and
    /// after it, as factors.
    pub reach: [f64; 2],
    /// Turns per length just before the ring and just after it, as factors.
    pub pace: [f64; 2],
    /// Radius per length just before and just after, added.
    pub widen: [f64; 2],
    /// The far end's weight in the turns of the stretch after the ring.
    pub weight: f64,
}
impl Default for Carry {
    fn default() -> Self {
        Self {
            lean: DQuat::IDENTITY,
            reach: [1.; 2],
            pace: [1.; 2],
            widen: [0.; 2],
            weight: 1.,
        }
    }
}
/// The side of a ring that faces the one before it, in [`Carry`]'s pairs.
pub(crate) const BEFORE: usize = 0;
/// The side that faces the next ring.
pub(crate) const AFTER: usize = 1;
impl Carry {
    fn is_plain(&self) -> bool {
        *self == Self::default()
    }
    /// Forgets the differences on one side, whose stretch is made anew.
    fn renew(&mut self, side: usize) {
        self.lean = DQuat::IDENTITY;
        self.reach[side] = 1.;
        self.pace[side] = 1.;
        self.widen[side] = 0.;
        if side == AFTER {
            self.weight = 1.;
        }
    }
    fn is_sound(&self) -> bool {
        let factors = [self.reach, self.pace].concat();
        self.lean.is_normalized()
            && factors.iter().all(|v| v.is_finite() && *v >= 0.)
            && self.widen.iter().all(|v| v.is_finite())
            && self.weight.is_finite()
            && self.weight > 0.
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpiralRing {
    /// Stays with the ring, so its keys do too.
    pub id: u32,
    pub at: DVec3,
    pub radius: f64,
    /// Turns to the next ring. The last ring keeps one unused.
    pub turns: f64,
    /// -1 (turns keep away from the ring) to 1 (they gather at it).
    pub bias: f64,
    /// Length of the center line from one coil to the next, up to the next
    /// ring, when the spiral winds by spacing; `turns` then follows it.
    #[serde(default)]
    pub spacing: f64,
    #[serde(default, skip_serializing_if = "Carry::is_plain")]
    pub carry: Carry,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SpiralOptions {
    pub rings: Vec<SpiralRing>,
    /// The ring whose values the panel shows.
    pub current: usize,
    /// How gradually the spacing and the radius change at the rings: 0 is
    /// sharp, 1 is round.
    pub easing: f64,
    /// Each ring's `spacing` is what counts and the coils are even: Easing
    /// and Bias do nothing, and the radius runs straight from ring to ring
    /// (Jason, 2027-01-01). Change it with [`Self::set_by_spacing`].
    #[serde(default)]
    pub by_spacing: bool,
    pub clockwise: bool,
    /// Degrees.
    pub start_angle: f64,
    /// Everything on the plane through the first ring that faces along the
    /// line there. Change it with [`Self::set_flat`].
    pub flat: bool,
    pub points_per_turn: u32,
    /// Where angle 0 is: its Z is the way the line first set off, its X the
    /// zero angle. A start that turns later takes the zero angle along.
    pub frame: DQuat,
    /// The first ring's radius before Flat set it to 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_start: Option<f64>,
}

impl Default for SpiralOptions {
    fn default() -> Self {
        Self::between(DVec3::ZERO, DVec3::Y)
    }
}

/// A frame with its Z along `way` and its zero angle up, or along X when
/// `way` is nearly upright itself.
fn start_frame(way: DVec3) -> DQuat {
    let z = way.try_normalize().unwrap_or(DVec3::Y);
    let up = if z.y.abs() > UPRIGHT {
        DVec3::X
    } else {
        DVec3::Y
    };
    frame_of(z, up - z * up.dot(z))
}

/// The frame with Z along `z` and X along `side` (square to `z`).
fn frame_of(z: DVec3, side: DVec3) -> DQuat {
    let x = side.normalize();
    DQuat::from_mat3(&DMat3::from_cols(x, z.cross(x), z)).normalize()
}

impl SpiralOptions {
    /// The spiral two clicks make.
    pub fn between(from: DVec3, to: DVec3) -> Self {
        let radius = from.distance(to) * START_RADIUS_SHARE;
        let ring = |id, at| SpiralRing {
            id,
            at,
            radius,
            turns: START_TURNS,
            bias: 0.,
            spacing: from.distance(to) / START_TURNS,
            carry: Carry::default(),
        };
        Self {
            rings: vec![ring(1, from), ring(2, to)],
            current: 1,
            easing: 1.,
            by_spacing: false,
            clockwise: false,
            start_angle: 0.,
            flat: false,
            points_per_turn: START_POINTS_PER_TURN,
            frame: start_frame(to - from),
            round_start: None,
        }
    }

    /// [`Self::between`] with the settings of the whole spiral kept.
    pub fn restarted(&self, from: DVec3, to: DVec3) -> Self {
        let mut o = Self {
            easing: self.easing,
            by_spacing: self.by_spacing,
            clockwise: self.clockwise,
            start_angle: self.start_angle,
            points_per_turn: self.points_per_turn,
            ..Self::between(from, to)
        };
        o.set_flat(self.flat);
        o
    }

    /// The ring whose turns a drag in the view changes: the current one, or
    /// the one before the last, as nothing winds on from that.
    pub fn wound_from(&self) -> usize {
        self.current.min(self.last().saturating_sub(1))
    }
    pub fn last(&self) -> usize {
        self.rings.len().saturating_sub(1)
    }

    /// The current ring.
    pub fn picked(&self) -> &SpiralRing {
        &self.rings[self.current.min(self.last())]
    }

    pub fn validate(&self) -> Result<()> {
        if self.rings.len() < FEWEST_RINGS {
            return Err(TWO_RINGS_STAY.into());
        }
        if self.rings.len() > MOST_RINGS {
            return Err(format!("A spiral can have at most {MOST_RINGS} rings"));
        }
        if self.current >= self.rings.len() {
            return Err("The spiral has no such ring".into());
        }
        let mut ids = std::collections::HashSet::new();
        for r in &self.rings {
            if !ids.insert(r.id) {
                return Err("Two rings of the spiral have the same id".into());
            }
            if !r.at.is_finite() {
                return Err("A ring's Position must be a number".into());
            }
            if !(r.radius.is_finite() && r.radius >= 0.) {
                return Err("Radius must be 0 or more".into());
            }
            if !(r.turns.is_finite() && r.turns >= 0.) {
                return Err("Turns must be 0 or more".into());
            }
            if !(-1. ..=1.).contains(&r.bias) {
                return Err("Bias must be -100 % to 100 %".into());
            }
            if self.by_spacing && !(r.spacing.is_finite() && r.spacing > 0.) {
                return Err("Spacing must be more than 0".into());
            }
            if !r.carry.is_sound() {
                return Err("The spiral's saved shape is damaged".into());
            }
        }
        if !(0. ..=1.).contains(&self.easing) {
            return Err("Easing must be 0 % to 100 %".into());
        }
        if !self.start_angle.is_finite() {
            return Err("Start Angle must be a number".into());
        }
        if !(LEAST_POINTS_PER_TURN..=MOST_POINTS_PER_TURN).contains(&self.points_per_turn) {
            return Err(format!(
                "Points per Turn must be {LEAST_POINTS_PER_TURN} to {MOST_POINTS_PER_TURN}"
            ));
        }
        if !self.frame.is_normalized()
            || self
                .round_start
                .is_some_and(|r| !(r.is_finite() && r >= 0.))
        {
            return Err("The spiral's saved shape is damaged".into());
        }
        if self.all_turns() * f64::from(self.points_per_turn) > MOST_POINTS {
            let less = if self.by_spacing {
                "a larger Spacing or fewer"
            } else {
                "fewer Turns or"
            };
            return Err(format!(
                "That makes more than {MOST_POINTS:.0} points: use {less} Points per Turn"
            ));
        }
        Ok(())
    }

    /// Turns from the first ring to the last.
    pub fn all_turns(&self) -> f64 {
        self.rings[..self.last()].iter().map(|r| r.turns).sum()
    }

    /// The curve and the rings' places, worked out.
    pub fn shape(&self) -> Result<SpiralShape> {
        let mut o = self.clone();
        o.settle();
        o.validate()?;
        Ok(SpiralShape::new(&o))
    }

    /// When the spiral winds by spacing, the turns that gives. To be called
    /// after any change to the rings.
    pub fn settle(&mut self) {
        if !self.by_spacing || self.rings.len() < FEWEST_RINGS {
            return;
        }
        let lengths = line_lengths(self);
        for (ring, length) in self.rings.iter_mut().zip(lengths) {
            if ring.spacing > 0. {
                ring.turns = length / ring.spacing;
            }
        }
    }

    /// Winds by spacing or by turns. Each stretch gets the spacing its turns
    /// have on average, or keeps the turns its spacing gave.
    pub fn set_by_spacing(&mut self, on: bool) {
        self.settle();
        if on && !self.by_spacing {
            let lengths = line_lengths(self);
            let whole: f64 = lengths.iter().sum();
            let usual = whole / self.all_turns().max(LEAST_SPACED_TURNS);
            let mut before = usual.max(LEAST_SPACING);
            for (i, ring) in self.rings.iter_mut().enumerate() {
                // The last ring, and points on one spot, go by the one before.
                if let Some(&length) = lengths.get(i).filter(|l| **l > LEAST_SPACING) {
                    before = length / ring.turns.max(LEAST_SPACED_TURNS);
                }
                ring.spacing = before;
            }
        }
        self.by_spacing = on;
        self.settle();
    }

    fn next_id(&self) -> u32 {
        self.rings.iter().map(|r| r.id).max().unwrap_or(0) + 1
    }

    /// A ring at `at` after ring `after`, which becomes the current one.
    /// After the last ring the spiral goes on with the radius and the coil
    /// spacing it had (Jason, 2027-01-01); between two rings the turns there
    /// are shared out by length.
    pub fn add_after(&mut self, after: usize, at: DVec3) -> Result<()> {
        self.validate()?;
        let after = after.min(self.last());
        let extends = after == self.last();
        let mut o = self.clone();
        let before = o.rings[after];
        o.rings.insert(
            after + 1,
            SpiralRing {
                id: self.next_id(),
                at,
                bias: 0.,
                carry: Carry::default(),
                ..before
            },
        );
        o.current = after + 1;
        // How long the stretches are doesn't depend on turns or radii.
        let lengths = SpiralShape::new(&o).lengths();
        if extends {
            let (was, new) = (lengths[after - 1], lengths[after]);
            let turns = o.rings[after - 1].turns;
            let on = if was > 0. {
                turns * new / was
            } else {
                START_TURNS
            };
            o.rings[after].turns = on;
            let spacing = o.rings[after - 1].spacing;
            o.rings[after].spacing = spacing;
            o.rings[after + 1].spacing = spacing;
        } else {
            let (to, from) = (lengths[after], lengths[after + 1]);
            let share = if to + from > 0. {
                to / (to + from)
            } else {
                0.5
            };
            let next = o.rings[after + 2].radius;
            o.rings[after].turns = before.turns * share;
            o.rings[after].carry.renew(AFTER);
            o.rings[after + 1].turns = before.turns * (1. - share);
            o.rings[after + 1].radius = before.radius + (next - before.radius) * share;
            o.rings[after + 2].carry.renew(BEFORE);
        }
        o.settle();
        o.validate()?;
        *self = o;
        Ok(())
    }

    /// A ring on the center line, `share` of the way along the stretch after
    /// ring `after`. The curve stays where it was, and the two sides share
    /// the turns (Jason, 2027-01-01).
    pub fn insert(&mut self, after: usize, share: f64) -> Result<()> {
        if after >= self.last() || !(share > 0. && share < 1.) {
            return Err("A ring goes between two others".into());
        }
        let shape = self.shape()?;
        let cut = shape.cut(after, share);
        let mut o = self.clone();
        o.rings.insert(
            after + 1,
            SpiralRing {
                id: self.next_id(),
                at: cut.at,
                radius: cut.radius,
                turns: shape.turns(after) - cut.turns,
                bias: 0.,
                spacing: self.rings[after].spacing,
                carry: Carry::default(),
            },
        );
        o.rings[after].turns = cut.turns;
        o.current = after + 1;
        cut.carry_into(&mut o);
        if o.by_spacing {
            // Only the line needs help: even coils are even in two parts
            // too. What the rings had for winding by turns waits there.
            for ring in &mut o.rings {
                let was = self.rings.iter().find(|r| r.id == ring.id);
                let was = was.map_or_else(Carry::default, |r| r.carry);
                (ring.carry.pace, ring.carry.widen) = (was.pace, was.widen);
                ring.carry.weight = was.weight;
            }
            o.settle();
        }
        o.validate()?;
        *self = o;
        Ok(())
    }

    /// [`Self::insert`] halfway along the longest stretch.
    pub fn insert_in_longest(&mut self) -> Result<()> {
        let lengths = self.shape()?.lengths();
        let longest = (0..lengths.len()).max_by(|&a, &b| lengths[a].total_cmp(&lengths[b]));
        self.insert(longest.unwrap_or(0), 0.5)
    }

    /// Takes ring `index` out. A middle one's turns join the stretch before
    /// it; an end one takes its stretch along.
    pub fn remove(&mut self, index: usize) -> Result<()> {
        if index >= self.rings.len() {
            return Err("The spiral has no such ring".into());
        }
        if self.rings.len() <= FEWEST_RINGS {
            return Err(TWO_RINGS_STAY.into());
        }
        if index == 0 {
            // The rest keeps its zero angle and where its coil starts.
            let (ring, sign) = (self.shape()?.ring(1), self.sign());
            let phase = sign * self.rings[0].turns * std::f64::consts::TAU;
            let side = DQuat::from_axis_angle(ring.along, phase) * ring.side;
            self.frame = frame_of(ring.along, side);
            self.round_start = None;
            self.rings.remove(0);
            self.rings[0].carry.reach[BEFORE] = 1.;
            self.rings[0].carry.pace[BEFORE] = 1.;
            self.rings[0].carry.widen[BEFORE] = 0.;
        } else {
            let gone = self.rings.remove(index);
            if let Some(next) = self.rings.get_mut(index) {
                next.carry.renew(BEFORE);
                let before = &mut self.rings[index - 1];
                before.turns += gone.turns;
                before.carry.renew(AFTER);
            }
        }
        if self.current > index || self.current > self.last() {
            self.current = self.current.saturating_sub(1);
        }
        self.settle();
        Ok(())
    }

    /// Takes ring `index` and every later one out.
    pub fn remove_from(&mut self, index: usize) -> Result<()> {
        if index < FEWEST_RINGS {
            return Err(TWO_RINGS_STAY.into());
        }
        self.rings.truncate(index);
        self.current = self.current.min(self.last());
        Ok(())
    }

    /// `count` rings: new ones go into the longest stretches without
    /// changing the curve, and too many go from the end.
    pub fn set_ring_count(&mut self, count: usize) -> Result<()> {
        if count < self.rings.len() {
            return self.remove_from(count);
        }
        if count > MOST_RINGS {
            return Err(format!("A spiral can have at most {MOST_RINGS} rings"));
        }
        let current = self.picked().id;
        while self.rings.len() < count {
            self.insert_in_longest()?;
        }
        let place = self.rings.iter().position(|r| r.id == current);
        self.current = place.unwrap_or(0);
        Ok(())
    }

    /// Flat on or off. Rings all of one size would all lie on one circle, so
    /// the first then goes to 0; off gives it its size back.
    pub fn set_flat(&mut self, flat: bool) {
        if flat == self.flat {
            return;
        }
        self.flat = flat;
        let first = self.rings[0].radius;
        if flat {
            let same = self.rings.iter().all(|r| r.radius == first);
            if same && self.round_start.is_none() {
                self.round_start = Some(first);
                self.rings[0].radius = 0.;
            }
        } else if let Some(was) = self.round_start.take()
            && first == 0.
        {
            self.rings[0].radius = was;
        }
    }

    /// Which way round the coil goes, seen from its end looking back.
    pub(crate) fn sign(&self) -> f64 {
        if self.clockwise { -1. } else { 1. }
    }
}

#[cfg(test)]
#[path = "spiral_tests.rs"]
mod tests;
