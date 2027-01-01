//! DForm (`operandi.bendBox`, Jason 2026-12-29): a pilot of a box-driven
//! Bend beside the ordinary one (`bend.rs`, which it leaves alone). If
//! testers like it, it replaces Bend and takes its name.
//!
//! The behaviour follows the public help page of another application's Bend
//! deformer: a box fitted to the object, a Strength and a Direction with a
//! handle each, the modes Limited, Within Box and Unlimited, and an Origin
//! (Bottom, Top, Center C-Shape, Center S-Shape). What that page leaves open,
//! and what is Operandi's own choice, is in docs/questions/bend-plus-plus.md.
//!
//! The box's Axis curls onto a circle and keeps its length: Strength is how
//! far the box turns from one end to the other. Its moving end leans toward
//! Direction.
//!
//! Before it bends, the rings along the box (`bend_rings.rs`) widen, narrow
//! and twist it. They can also turn the way it leans (`bend_curve.rs`).
use crate::deformers::bend_curve::{BendCurve, Piece};
use crate::deformers::bend_rings::{BendRings, MOST_RINGS, RingReach, RingShape};
use crate::deformers::deform_box::DeformBox;
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use std::collections::BTreeSet;

/// Less bend than this (radians) changes nothing.
const NO_BEND: f64 = 1e-12;
/// Places along the box where [`BendBoxOptions::may_fold`] looks, besides
/// the rings.
const FOLD_CHECKS: usize = 32;
/// Arcs the curve is made of where a falloff or a turned ring changes the
/// bend on the way: enough that they look like one curve.
const FINE_ARCS: usize = 128;
/// The bend (radians) [`BendBoxOptions::end_travel`] tries: small enough
/// that the end moves in a straight line.
const SMALL_BEND: f64 = 1e-4;
/// Places per box length where [`BendBoxOptions::share_at`] looks, and how
/// many box lengths past each end.
const SHARE_CHECKS: i32 = 48;
const SHARE_REACH: i32 = 1;
/// The start stays this share of the box's length short of the far end.
const START_ROOM: f64 = 0.01;
/// How far past an end ring a point still counts as level with it, as a
/// share of the box's length: only for rounding.
const LEVEL_WITH_RING: f64 = 1e-6;

/// What happens to points outside the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BendMode {
    /// The part between the box's ends bends; the rest follows along
    /// straight.
    #[default]
    Limited,
    /// Only points in the box bend; the rest stay put.
    WithinBox,
    /// Everything bends, the box only sets how tightly.
    Unlimited,
}

/// Where in the box the bend starts: the part that stays where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BendOrigin {
    #[default]
    Bottom,
    Top,
    /// Both halves lean the same way.
    CenterC,
    /// The halves lean opposite ways.
    CenterS,
}

/// DForm's settings, in world space.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BendBoxOptions {
    pub area: DeformBox,
    /// Degrees the box turns from end to end.
    pub strength: f64,
    /// Degrees round the box's Axis: the way the bend leans from its start,
    /// up to the first ring that turns it.
    pub direction: f64,
    pub mode: BendMode,
    pub origin: BendOrigin,
    /// Size, twist and turns of the bend along the box.
    pub rings: BendRings,
    /// Whether the views draw the box's outline; the handles always show.
    pub show_box: bool,
}

impl BendBoxOptions {
    pub fn validate(&self) -> Result<()> {
        if !(self.strength.is_finite() && self.direction.is_finite()) {
            return Err("DForm values must be finite".into());
        }
        self.rings.validate()?;
        self.area.validate()
    }

    /// Where the bend starts, on the box's Axis.
    pub fn start(&self) -> DVec3 {
        match self.origin {
            BendOrigin::Bottom => self.area.end(false),
            BendOrigin::Top => self.area.end(true),
            BendOrigin::CenterC | BendOrigin::CenterS => self.area.center,
        }
    }

    /// The end the Strength handle sits on: the one that moves (the top
    /// with a Center origin).
    pub fn moving_end_is_top(&self) -> bool {
        self.origin != BendOrigin::Top
    }

    /// These settings ready to move many points.
    pub fn placer(&self) -> BendPlacer<'_> {
        BendPlacer {
            options: self,
            rings: (!self.rings.is_plain()).then(|| RingShape::new(&self.rings)),
            curve: self.curve(self.strength.to_radians()),
            bottom: self.area.end(false),
            up: self.area.along(),
            length: self.area.length(),
        }
    }

    /// How strongly the current ring acts on points, ready for many.
    pub(crate) fn reach(&self) -> BendReach<'_> {
        let ring = self.rings.picked();
        let end = self.rings.is_end(self.rings.current);
        let shapes = ring.size != 1. || ring.twist != 0.;
        let turns = !end && (ring.turn != 0. || ring.bend != 1.);
        let start = self.rings.turned_by(self.start_share());
        let whole = BendRamp {
            from: start,
            over: start.max(1. - start),
            way: 0.,
        };
        BendReach {
            placer: self.placer(),
            // A ring in between that does nothing yet shows what it would
            // shape.
            ring: (shapes || !(end || turns)).then(|| RingReach::new(&self.rings)),
            bend: if turns {
                Some(self.turned_part().unwrap_or(whole))
            } else {
                (end && !shapes).then_some(whole)
            },
        }
    }

    /// The part the current ring's turn moves. `None` for all of it: below a
    /// Center start a ring turns both sides.
    fn turned_part(&self) -> Option<BendRamp> {
        let (list, i) = (&self.rings.list, self.rings.current);
        let from = list[i].at;
        let (next, way) = match self.origin {
            BendOrigin::Top => (list[i - 1].at, -1.),
            BendOrigin::CenterC | BendOrigin::CenterS if from < self.start_share() => {
                return None;
            }
            _ => (list[i + 1].at, 1.),
        };
        // Its turn begins to blend in before it.
        let from = from - way * self.rings.turn_reach(i);
        let [from, next] = [from, next].map(|share| self.rings.turned_by(share));
        Some(BendRamp {
            from,
            over: (next - from).abs(),
            way,
        })
    }

    /// These settings with what [`Self::reach`] doesn't read at its start
    /// value.
    pub(crate) fn for_reach(&self) -> Self {
        let mut o = Self {
            strength: 0.,
            direction: 0.,
            show_box: false,
            ..self.clone()
        };
        for ring in &mut o.rings.list {
            (ring.size, ring.twist, ring.turn, ring.bend) = (1., 0., 0., 1.);
        }
        // Whether it shapes and whether it turns, not how much.
        let ring = self.rings.picked();
        let kept = o.rings.picked_mut();
        kept.size = f64::from(u8::from(ring.size == 1. && ring.twist == 0.));
        kept.turn = f64::from(u8::from(ring.turn != 0. || ring.bend != 1.));
        o
    }

    /// Where world point `p` goes. For more than a few points keep the
    /// [`Self::placer`].
    pub fn place(&self, p: DVec3) -> DVec3 {
        self.placer().place(p)
    }

    /// Where a step `out` from the box's middle line, at `share` (0 bottom
    /// to 1 top) of its length, ends up when only the bend acts: what the
    /// curve and the rings are drawn with. For more than a few points keep
    /// the [`Self::placer`].
    pub fn on_curve(&self, share: f64, out: DVec3) -> DVec3 {
        self.placer().on_curve(share, out)
    }

    /// The way the curve runs at `share`, from the bottom to the top.
    pub fn curve_direction(&self, share: f64) -> DVec3 {
        self.placer().curve_direction(share)
    }

    /// The ring on the end that stays, whose arrow is Direction.
    pub fn start_ring(&self) -> usize {
        if self.origin == BendOrigin::Top {
            self.rings.list.len() - 1
        } else {
            0
        }
    }

    /// The way the bend leans from ring `index` on, in degrees round the
    /// Axis; at the end it runs to, the way it leans up to there. Each ring
    /// between the ends adds its turn, counted from the start ring.
    pub fn direction_at(&self, index: usize) -> f64 {
        let start = self.start_ring();
        let passed = start.min(index)..=start.max(index);
        let turns = passed.filter(|&i| !self.rings.is_end(i));
        self.direction + turns.map(|i| self.rings.list[i].turn).sum::<f64>()
    }

    /// [`BendRings::add`] with the Bend of the stretch it lands in, so
    /// nothing changes yet.
    pub fn add_ring(&mut self, at: f64) -> Result<()> {
        self.rings.add(at)?;
        if self.origin == BendOrigin::Top {
            // There a stretch belongs to the ring above it.
            let above = self.rings.list[self.rings.current + 1].bend;
            self.rings.picked_mut().bend = above;
        }
        Ok(())
    }

    /// [`Self::add_ring`] in the middle of the widest gap.
    pub fn add_ring_in_widest_gap(&mut self) -> Result<()> {
        self.add_ring(self.rings.widest_gap())
    }

    /// `count` rings: more go in the widest gaps, fewer drop from the top
    /// down. The two on the ends always stay.
    pub fn set_ring_count(&mut self, count: usize) -> Result<()> {
        let count = count.clamp(2, MOST_RINGS);
        while self.rings.list.len() < count {
            self.add_ring_in_widest_gap()?;
        }
        self.rings.drop_to(count);
        Ok(())
    }

    /// The ring on the end the bend runs to: nothing past it bends.
    pub fn far_ring(&self) -> usize {
        self.rings.list.len() - 1 - self.start_ring()
    }

    /// Where the bend starts, as a share of the box's length.
    fn start_share(&self) -> f64 {
        match self.origin {
            BendOrigin::Bottom => 0.,
            BendOrigin::Top => 1.,
            BendOrigin::CenterC | BendOrigin::CenterS => 0.5,
        }
    }

    /// The way the bend leans at `share`, and how much of it there is: 1,
    /// or less close to a ring that turns it, where one way fades into the
    /// other. Half round it fades out and comes back the other way, so an S
    /// stays flat.
    fn lean_at(&self, share: f64) -> DVec3 {
        let list = &self.rings.list;
        // The ring nearer the start says which way.
        let towards = |stretch: usize| {
            let nearer = usize::from(self.origin == BendOrigin::Top);
            self.area.direction(self.direction_at(stretch + nearer))
        };
        let last = list.len() - 2;
        let i = list.partition_point(|r| r.at <= share).clamp(1, last + 1) - 1;
        // The ring this near blends its two sides.
        let near = (1..=last).find(|&ring| {
            self.rings.turns(ring) && (share - list[ring].at).abs() < self.rings.turn_reach(ring)
        });
        near.map_or_else(
            || towards(i),
            |ring| {
                let past = (share - list[ring].at) / self.rings.turn_reach(ring);
                towards(ring - 1).lerp(towards(ring), (past + 1.) / 2.)
            },
        )
    }

    /// Whether the bend is the same from end to end.
    fn is_even(&self) -> bool {
        let list = &self.rings.list;
        list.iter().enumerate().all(|(i, ring)| {
            if self.rings.is_end(i) {
                ring.falloff == 0.
            } else {
                !self.rings.turns(i)
            }
        }) && list.iter().all(|ring| ring.bend == 1.)
    }

    /// The arcs from the bottom to the top for a bend of `turn` radians in
    /// all, cut where the bend starts.
    fn pieces(&self, turn: f64) -> Vec<Piece> {
        let start = self.start_share();
        let arcs = if self.is_even() { 1 } else { FINE_ARCS };
        let mut ends: Vec<f64> = (0..=arcs).map(|n| n as f64 / arcs as f64).collect();
        let index = ends.partition_point(|&end| end < start);
        if ends[index] != start {
            ends.insert(index, start);
        }
        let mut out: Vec<Piece> = ends
            .windows(2)
            .map(|end| {
                let middle = (end[0] + end[1]) / 2.;
                let lean = self.lean_at(middle);
                let much = lean.length();
                let opposes = self.origin == BendOrigin::CenterS && end[0] < start;
                let bend = much * self.rings.tightness(middle);
                Piece {
                    from: end[0],
                    to: end[1],
                    lean: lean
                        .try_normalize()
                        .unwrap_or_else(|| self.area.direction(self.direction)),
                    bend: if opposes { -bend } else { bend },
                }
            })
            .collect();
        // Where a falloff or a turn takes some away, the rest bends more: it
        // turns by Strength in all, each way counted. The rings' own Bend
        // comes on top, so it leaves the other stretches as they are.
        let all: f64 = out.iter().map(|p| p.bend.abs() * (p.to - p.from)).sum();
        for piece in &mut out {
            let middle = (piece.from + piece.to) / 2.;
            let own = self.rings.bend_at(middle, self.origin == BendOrigin::Top);
            piece.bend *= own * turn / (all * self.area.length());
        }
        out
    }

    /// The curve for a bend of `turn` radians; `None` when it is straight.
    fn curve(&self, turn: f64) -> Option<BendCurve> {
        (turn.abs() >= NO_BEND).then(|| {
            BendCurve::new(
                self.pieces(turn),
                self.area.along(),
                self.area.length(),
                self.start_share(),
                self.start(),
                self.mode == BendMode::Unlimited,
            )
        })
    }

    /// How far the moving end goes for each radian of Strength while the
    /// bend is still small, in metres.
    pub fn end_travel(&self) -> DVec3 {
        let top = self.moving_end_is_top();
        let share = if top { 1. } else { 0. };
        self.curve(SMALL_BEND).map_or(DVec3::ZERO, |curve| {
            (curve.at(share).0 - self.area.end(top)) / SMALL_BEND
        })
    }

    /// How far up the box point `p` of the bent mesh was before it bent, as
    /// a share of its length, with how far it is from the curve there. The
    /// rings keep a point at its height, so only the bend matters.
    fn share_at(&self, p: DVec3) -> Option<(f64, f64)> {
        let placer = self.placer();
        let middle = |share: f64| placer.on_curve(share, DVec3::ZERO);
        // How far `p` is ahead of the curve's cross-section at `share`.
        let ahead = |share: f64| (p - middle(share)).dot(placer.curve_direction(share));
        let (low, high) = (-SHARE_REACH as f64, 1. + SHARE_REACH as f64);
        let mut found = Vec::new();
        // Straight on past where it looks.
        let length = self.area.length();
        let (first, last) = (ahead(low), ahead(high));
        if first <= 0. {
            found.push(low + first / length);
        }
        if last >= 0. {
            found.push(high + last / length);
        }
        let share = |i: i32| i as f64 / SHARE_CHECKS as f64;
        for i in -SHARE_REACH * SHARE_CHECKS..(1 + SHARE_REACH) * SHARE_CHECKS {
            let (mut from, mut to) = (share(i), share(i + 1));
            if !(ahead(from) >= 0. && ahead(to) < 0.) {
                continue;
            }
            for _ in 0..f64::MANTISSA_DIGITS {
                let half = (from + to) / 2.;
                if ahead(half) >= 0. {
                    from = half;
                } else {
                    to = half;
                }
            }
            found.push(from);
        }
        found
            .into_iter()
            .map(|s| (s, p.distance(middle(s))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The same bend starting where point `p` of the bent mesh is (Jason,
    /// 2026-12-30). The far end stays where it was before the bend; with a
    /// Center origin the whole box moves along itself. `mirror` is the other
    /// place `p` may stand for, with Symmetry on.
    pub fn started_at(&self, p: DVec3, mirror: Option<DVec3>) -> Result<Self> {
        let (share, _) = [Some(p), mirror]
            .into_iter()
            .flatten()
            .filter_map(|p| self.share_at(p))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .ok_or("The bend can't start there")?;
        let length = self.area.length();
        let mut o = self.clone();
        let room = match self.origin {
            BendOrigin::Bottom => {
                o.area = self.area.with_end_moved(false, share * length);
                1. - share
            }
            BendOrigin::Top => {
                o.area = self.area.with_end_moved(true, (share - 1.) * length);
                share
            }
            BendOrigin::CenterC | BendOrigin::CenterS => {
                o.area.center += self.area.along() * ((share - 0.5) * length);
                1.
            }
        };
        if room < START_ROOM {
            return Err("Click before the far end of the box to start the bend there".into());
        }
        Ok(o)
    }

    /// Whether the box is bent so tightly for its width that its inner side
    /// turns over: what is there would go through itself.
    pub fn may_fold(&self) -> bool {
        if self.strength == 0. {
            return false;
        }
        let shape = RingShape::new(&self.rings);
        let up = self.area.along();
        let middle = self.area.at(0., 0., 0.);
        let corners = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(side, other)| self.area.at(0., side, other) - middle);
        self.pieces(self.strength.to_radians()).iter().any(|piece| {
            let first = (piece.from * FOLD_CHECKS as f64).floor() as usize;
            let last = (piece.to * FOLD_CHECKS as f64).ceil() as usize;
            let rings = self.rings.list.iter().map(|ring| ring.at);
            let checks = (first..=last).map(|i| i as f64 / FOLD_CHECKS as f64);
            checks.chain(rings).any(|share| {
                let share = share.clamp(piece.from, piece.to);
                corners
                    .iter()
                    .any(|&corner| shape.place(share, corner, up).dot(piece.lean) * piece.bend > 1.)
            })
        })
    }
}

/// [`BendBoxOptions`] with what every point shares worked out once.
pub struct BendPlacer<'a> {
    options: &'a BendBoxOptions,
    /// `None` when the rings change nothing.
    rings: Option<RingShape>,
    /// `None` without a bend.
    curve: Option<BendCurve>,
    bottom: DVec3,
    up: DVec3,
    length: f64,
}
impl BendPlacer<'_> {
    /// Where world point `p` goes.
    pub fn place(&self, p: DVec3) -> DVec3 {
        if self.options.mode == BendMode::WithinBox && !self.options.area.contains(p) {
            return p;
        }
        self.place_on_box(p)
    }

    /// [`Self::place`] without the box test, so the box's own outline
    /// follows whatever the Mode.
    pub fn place_on_box(&self, p: DVec3) -> DVec3 {
        let Some(rings) = &self.rings else {
            return self.curl(p);
        };
        let from = p - self.bottom;
        let height = from.dot(self.up);
        if self.stays(height) {
            return p;
        }
        let along = self.up * height;
        let side = rings.place(height / self.length, from - along, self.up);
        self.curl(self.bottom + along + side)
    }

    /// The bend alone.
    fn curl(&self, p: DVec3) -> DVec3 {
        let Some(curve) = &self.curve else {
            return p;
        };
        let from = p - self.bottom;
        let height = from.dot(self.up);
        let (at, frame) = curve.at(height / self.length);
        at + frame * (from - self.up * height)
    }

    /// [`BendBoxOptions::on_curve`].
    pub fn on_curve(&self, share: f64, out: DVec3) -> DVec3 {
        self.curl(self.bottom + self.up * (self.length * share) + out)
    }

    /// [`BendBoxOptions::curve_direction`].
    pub fn curve_direction(&self, share: f64) -> DVec3 {
        self.curve
            .as_ref()
            .map_or(self.up, |curve| curve.at(share).1 * self.up)
    }

    /// Whether a point `height` up from the bottom end is past the end the
    /// bend starts from, where that end's ring doesn't reach either (Jason,
    /// 2026-12-30). Points level with the ring are the ring's.
    fn stays(&self, height: f64) -> bool {
        let slack = self.length * LEVEL_WITH_RING;
        self.options.mode == BendMode::Limited
            && match self.options.origin {
                BendOrigin::Bottom => height < -slack,
                BendOrigin::Top => height > self.length + slack,
                BendOrigin::CenterC | BendOrigin::CenterS => false,
            }
    }
}

/// Shading that grows along the box as the bend turns
/// ([`BendRings::turned_by`]): nothing at share `from`, all there `over`
/// further on.
#[derive(Clone, Copy)]
struct BendRamp {
    from: f64,
    over: f64,
    /// 1 only toward the top, -1 only toward the bottom, 0 both ways.
    way: f64,
}
impl BendRamp {
    fn value(&self, share: f64) -> f64 {
        let past = share - self.from;
        if past * self.way < 0. {
            return 0.;
        }
        (past.abs() / self.over).min(1.)
    }
}

/// See [`BendBoxOptions::reach`].
pub(crate) struct BendReach<'a> {
    placer: BendPlacer<'a>,
    /// What the current ring sizes and twists.
    ring: Option<RingReach>,
    /// The bend, or the part of it the ring turns.
    bend: Option<BendRamp>,
}
impl BendReach<'_> {
    /// 1 where the current ring, or the bend, acts most to 0 where it does
    /// nothing, for a point at `p` in the world before the bend.
    pub fn at(&self, p: DVec3) -> f64 {
        let placer = &self.placer;
        let height = (p - placer.bottom).dot(placer.up);
        let outside =
            placer.options.mode == BendMode::WithinBox && !placer.options.area.contains(p);
        if outside || placer.stays(height) {
            return 0.;
        }
        let share = height / placer.length;
        let shaped = self.ring.as_ref().map_or(0., |ring| ring.value(share));
        let bent = self.bend.map_or(0., |ramp| {
            ramp.value(self.placer.options.rings.turned_by(share))
        });
        shaped.max(bent)
    }
}

/// Bend `points` of `mesh` (local coordinates under `world`) with `place`,
/// a world-space move. With `weights` each point goes its weight's share of
/// the way, as the other Deform tools.
pub(crate) fn move_points(
    mesh: &mut Mesh,
    points: &BTreeSet<u32>,
    world: DMat4,
    weights: Option<&[f64]>,
    place: impl Fn(DVec3) -> DVec3,
) -> Result<()> {
    let determinant = world.determinant();
    if determinant.abs() < 1e-18 || !determinant.is_finite() {
        return Err("DForm needs an invertible item transform".into());
    }
    let local = world.inverse();
    for &v in points {
        let Some(p) = mesh.vertices.get_mut(v as usize) else {
            continue;
        };
        let w = weights.map_or(1., |w| w.get(v as usize).copied().unwrap_or(0.));
        let at = world.transform_point3(*p);
        let to = place(at);
        if w == 0. || to == at {
            continue;
        }
        *p = local.transform_point3(at + (to - at) * w);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    /// A 1 x 2 x 1 m box standing on the ground, leaning toward X.
    fn standing(strength: f64) -> BendBoxOptions {
        BendBoxOptions {
            area: DeformBox {
                center: DVec3::Y,
                size: DVec3::new(1., 2., 1.),
                ..Default::default()
            },
            strength,
            ..Default::default()
        }
    }
    fn near(a: DVec3, b: DVec3) {
        assert!((a - b).length() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn a_quarter_turn_keeps_the_length_and_the_bottom() {
        let o = standing(90.);
        let radius = 2. / FRAC_PI_2;
        near(o.place(DVec3::ZERO), DVec3::ZERO);
        near(o.place(DVec3::new(0.5, 0., 0.3)), DVec3::new(0.5, 0., 0.3));
        near(o.place(DVec3::Y * 2.), DVec3::new(radius, radius, 0.));
        // Points one step apart up the middle stay that far apart round
        // the arc.
        let step = o.place(DVec3::Y * 0.4).distance(o.place(DVec3::Y * 0.6));
        assert!((step - 2. * radius * (0.1 / radius).sin()).abs() < 1e-9);
    }

    #[test]
    fn direction_turns_the_lean() {
        let mut o = standing(90.);
        o.direction = 90.;
        let top = o.place(DVec3::Y * 2.);
        assert!(top.x.abs() < 1e-9 && top.z < -1., "{top}");
        o.direction = 180.;
        assert!(o.place(DVec3::Y * 2.).x < -1.);
        o.direction = 0.;
        o.strength = -90.;
        assert!(o.place(DVec3::Y * 2.).x < -1.);
    }

    #[test]
    fn modes_differ_only_outside_the_box() {
        let above = DVec3::Y * 3.;
        let below = DVec3::new(0.2, -1., 0.);
        let mut o = standing(90.);
        let radius = 2. / FRAC_PI_2;
        // Limited: straight on past the top; the part below stays.
        near(o.place(above), DVec3::new(radius + 1., radius, 0.));
        near(o.place(below), below);
        o.mode = BendMode::WithinBox;
        near(o.place(above), above);
        near(o.place(DVec3::new(0.6, 1., 0.)), DVec3::new(0.6, 1., 0.));
        o.mode = BendMode::Unlimited;
        let (sin, cos) = (3. / radius).sin_cos();
        near(
            o.place(above),
            DVec3::new(radius - radius * cos, radius * sin, 0.),
        );
        assert!(o.place(below).distance(below) > 0.1);
        // In the box all three agree.
        for p in [DVec3::new(0.5, 2., -0.5), DVec3::new(-0.3, 0.7, 0.1)] {
            let all = [BendMode::Limited, BendMode::WithinBox, BendMode::Unlimited]
                .map(|mode| BendBoxOptions { mode, ..o.clone() }.place(p));
            near(all[0], all[1]);
            near(all[0], all[2]);
        }
    }

    #[test]
    fn origins_hold_their_own_part_still() {
        let mut o = standing(180.);
        o.origin = BendOrigin::Top;
        near(o.place(DVec3::Y * 2.), DVec3::Y * 2.);
        near(o.place(DVec3::ZERO), DVec3::new(4. / PI, 2., 0.));
        o.origin = BendOrigin::CenterC;
        near(o.place(DVec3::Y), DVec3::Y);
        let (top, bottom) = (o.place(DVec3::Y * 2.), o.place(DVec3::ZERO));
        assert!(top.x > 0.5);
        near(bottom, DVec3::new(top.x, 2. - top.y, 0.));
        o.origin = BendOrigin::CenterS;
        near(o.place(DVec3::Y), DVec3::Y);
        near(o.place(DVec3::Y * 2.), top);
        near(o.place(DVec3::ZERO), DVec3::new(-top.x, 2. - top.y, 0.));
    }

    #[test]
    fn nothing_moves_without_strength() {
        let p = DVec3::new(0.3, 1.7, -0.2);
        assert_eq!(standing(0.).place(p), p);
        let mut flat = standing(30.);
        flat.area.size.y = 0.;
        assert!(flat.validate().is_err());
        assert!(standing(f64::NAN).validate().is_err());
    }

    use crate::deformers::bend_rings::BendRing;

    fn ring(at: f64, size: f64, twist: f64) -> BendRing {
        BendRing {
            id: 0,
            at,
            size,
            twist,
            turn: 0.,
            falloff: 0.,
            bend: 1.,
        }
    }

    #[test]
    fn rings_size_and_twist_without_a_bend() {
        let mut o = standing(0.);
        o.rings.list = vec![ring(0., 1., 0.), ring(1., 0.5, 90.)];
        near(o.place(DVec3::X * 0.5), DVec3::X * 0.5);
        // The top is half as wide and a quarter turn round, at its height.
        near(o.place(DVec3::new(0.5, 2., 0.)), DVec3::new(0., 2., -0.25));
        // Past the top the top ring's values hold.
        near(o.place(DVec3::new(0.5, 3., 0.)), DVec3::new(0., 3., -0.25));
        o.mode = BendMode::WithinBox;
        near(o.place(DVec3::new(0.5, 3., 0.)), DVec3::new(0.5, 3., 0.));
        // The middle line itself never moves sideways.
        near(o.place(DVec3::Y * 1.3), DVec3::Y * 1.3);
    }

    #[test]
    fn a_ring_shapes_first_and_then_the_bend_carries_it() {
        let mut o = standing(90.);
        o.rings.list = vec![ring(0., 1., 0.), ring(0.5, 2., 0.), ring(1., 1., 0.)];
        let plain = standing(90.);
        let p = DVec3::new(0.2, 1., -0.3);
        near(o.place(p), plain.place(DVec3::new(0.4, 1., -0.6)));
        near(o.on_curve(0.5, DVec3::ZERO), plain.place(DVec3::Y));
        // The curve leaves straight up and ends level.
        near(o.curve_direction(0.), DVec3::Y);
        near(o.curve_direction(1.), DVec3::X);
        o.origin = BendOrigin::Top;
        near(o.curve_direction(1.), DVec3::Y);
        near(o.curve_direction(0.), DVec3::new(-1., 0., 0.));
    }

    #[test]
    fn the_current_ring_reaches_to_its_neighbours() {
        let mut o = standing(60.);
        o.rings.add(0.5).unwrap();
        o.rings.add(0.75).unwrap();
        o.rings.current = 1;
        let at = |o: &BendBoxOptions, y: f64| o.reach().at(DVec3::new(0.4, y, 0.));
        assert!((at(&o, 1.) - 1.).abs() < 1e-9);
        for y in [-1., 0., 1.5, 1.7, 2., 3.] {
            assert!(at(&o, y).abs() < 1e-9, "{y}: {}", at(&o, y));
        }
        // Rising all the way to the ring, falling after it.
        let up = [0., 0.25, 0.5, 0.75, 1.].map(|y| at(&o, y));
        assert!(up.windows(2).all(|w| w[0] < w[1]), "{up:?}");
        let down = [1., 1.1, 1.25, 1.4, 1.5].map(|y| at(&o, y));
        assert!(down.windows(2).all(|w| w[0] > w[1]), "{down:?}");
        // The far end's ring carries on past it; the start's doesn't.
        for end in [0, 3] {
            o.rings.list[end].size = 0.8;
        }
        o.rings.current = 3;
        assert_eq!(at(&o, 3.), 1.);
        o.rings.current = 0;
        assert_eq!((at(&o, 0.), at(&o, -0.1)), (1., 0.));
        o.mode = BendMode::Unlimited;
        assert_eq!(at(&o, -0.1), 1.);
        o.mode = BendMode::WithinBox;
        assert_eq!(at(&o, -0.1), 0.);
        // Neither the bend nor the rings' values count.
        let mut other = o.clone();
        (other.strength, other.rings.list[1].size) = (10., 3.);
        assert_eq!(other.for_reach(), o.for_reach());
        o.rings.current = 1;
        assert_eq!(at(&o.for_reach(), 0.7), at(&o, 0.7));
    }

    /// Jason, 2026-12-30: with the bottom ring current the shading was
    /// strongest where nothing had moved.
    #[test]
    fn a_plain_end_ring_shows_the_bend() {
        let mut o = standing(60.);
        o.rings.add(0.5).unwrap();
        let at = |o: &BendBoxOptions, y: f64| o.for_reach().reach().at(DVec3::new(0.4, y, 0.));
        for end in [0, 2] {
            o.rings.current = end;
            o.origin = BendOrigin::Bottom;
            assert_eq!(
                [-1., 0., 1., 2., 3.].map(|y| at(&o, y)),
                [0., 0., 0.5, 1., 1.]
            );
            o.origin = BendOrigin::Top;
            assert_eq!(
                [-1., 0., 1., 2., 3.].map(|y| at(&o, y)),
                [1., 1., 0.5, 0., 0.]
            );
            o.origin = BendOrigin::CenterS;
            assert_eq!(
                [-1., 0., 1., 1.5, 2.].map(|y| at(&o, y)),
                [1., 1., 0., 0.5, 1.]
            );
        }
        // Sized, it shows what it shapes instead.
        o.origin = BendOrigin::Bottom;
        o.rings.current = 0;
        o.rings.picked_mut().size = 0.5;
        assert_eq!([0., 1., 2.].map(|y| at(&o, y)), [1., 0., 0.]);
    }

    /// The bend with rings between the ends turned by these degrees.
    fn with_turns(mut o: BendBoxOptions, turns: &[(f64, f64)]) -> BendBoxOptions {
        for &(at, turn) in turns {
            o.rings.add(at).unwrap();
            o.rings.picked_mut().turn = turn;
        }
        o
    }

    #[test]
    fn a_ring_turned_half_round_makes_an_s() {
        let o = with_turns(standing(120.), &[(0.5, 180.)]);
        // The top runs straight up again.
        near(o.curve_direction(0.), DVec3::Y);
        near(o.curve_direction(1.), DVec3::Y);
        let (half, top) = (o.place(DVec3::Y), o.place(DVec3::Y * 2.));
        near(top, half * 2.);
        assert!(top.x > 0.6 && top.z.abs() < 1e-12, "{top}");
        // Past the top it goes straight on; a point beside stays beside.
        near(
            o.place(DVec3::new(0.4, 3., 0.)),
            top + DVec3::new(0.4, 1., 0.),
        );
    }

    #[test]
    fn a_quarter_turn_heads_off_sideways() {
        // It leans toward X, and past the ring toward -Z, blended round it.
        let o = with_turns(standing(180.), &[(0.5, 90.)]);
        let early = o.curve_direction(0.25);
        assert!(early.x > 0.5 && early.z.abs() < 1e-12, "{early}");
        assert!(o.curve_direction(1.).z < -0.9);
        assert!(o.place(DVec3::Y * 2.).z < -0.4);
    }

    #[test]
    fn turns_leave_no_corner_and_keep_the_length() {
        let turns = [(0.3, 70.), (0.6, 180.), (0.8, -25.)];
        for origin in [
            BendOrigin::Bottom,
            BendOrigin::Top,
            BendOrigin::CenterC,
            BendOrigin::CenterS,
        ] {
            for mode in [BendMode::Limited, BendMode::Unlimited] {
                let mut o = with_turns(standing(200.), &turns);
                (o.origin, o.mode, o.direction) = (origin, mode, 15.);
                // Where the bend starts nothing moves.
                near(o.place(o.start()), o.start());
                near(o.curve_direction(o.start_share()), DVec3::Y);
                let placer = o.placer();
                let share = |i: i32| f64::from(i) / 1000.;
                for i in -200..1200 {
                    let ends = [share(i), share(i + 1)];
                    let [a, b] = ends.map(|s| placer.on_curve(s, DVec3::ZERO));
                    assert!((a.distance(b) - 0.002).abs() < 1e-7, "{origin:?} {i}");
                    let [a, b] = ends.map(|s| placer.curve_direction(s));
                    assert!(a.distance(b) < 0.012, "{origin:?} {i}");
                    // No turning round the curve either.
                    let [a, b] = ends
                        .map(|s| placer.on_curve(s, DVec3::Z) - placer.on_curve(s, DVec3::ZERO));
                    assert!(a.distance(b) < 0.012, "{origin:?} {i}");
                }
            }
        }
    }

    #[test]
    fn a_new_ring_changes_nothing_until_it_turns() {
        let points = [DVec3::ZERO, DVec3::new(0.3, 1.7, 0.1)];
        for origin in [BendOrigin::Bottom, BendOrigin::Top, BendOrigin::CenterS] {
            let mut o = with_turns(standing(80.), &[(0.5, 60.)]);
            o.origin = origin;
            let before = points.map(|p| o.place(p));
            for at in [0.2, 0.9] {
                o.rings.add(at).unwrap();
            }
            for (p, was) in points.into_iter().zip(before) {
                near(o.place(p), was);
            }
        }
        // The start's arrow turns all of it; the ends have no turn of their
        // own.
        let mut o = with_turns(standing(80.), &[(0.5, 60.)]);
        (o.rings.list[0].turn, o.rings.list[2].turn) = (20., 20.);
        o.direction = 10.;
        assert_eq!([0, 1, 2].map(|i| o.direction_at(i)), [10., 70., 70.]);
        o.origin = BendOrigin::Top;
        assert_eq!([0, 1, 2].map(|i| o.direction_at(i)), [70., 70., 10.]);
    }

    /// Jason, 2026-12-30: "adjust the amount of bend per ring".
    #[test]
    fn a_rings_bend_acts_up_to_the_next_ring_and_leaves_the_rest() {
        let degrees = |o: &BendBoxOptions, from: f64, to: f64| {
            let [a, b] = [from, to].map(|s| o.curve_direction(s));
            a.angle_between(b).to_degrees()
        };
        for origin in [BendOrigin::Bottom, BendOrigin::Top] {
            let mut o = standing(90.);
            o.origin = origin;
            for at in [1. / 3., 2. / 3.] {
                o.add_ring(at).unwrap();
            }
            // The middle stretch belongs to the ring nearer the start.
            o.rings.list[if origin == BendOrigin::Top { 2 } else { 1 }].bend = 0.;
            o.validate().unwrap();
            assert!(degrees(&o, 0.45, 0.55) < 1e-5, "{origin:?}");
            let even = 90. * 0.1;
            for (from, to) in [(0., 0.1), (0.9, 1.)] {
                assert!(
                    (degrees(&o, from, to) - even).abs() < 0.2,
                    "{origin:?} {from}"
                );
            }
            // Twice as tight: that stretch turns twice as far.
            o.rings.list[if origin == BendOrigin::Top { 2 } else { 1 }].bend = 2.;
            assert!((degrees(&o, 0.45, 0.55) - even * 2.).abs() < 0.2);
            assert!((degrees(&o, 0., 0.1) - even).abs() < 0.2);
            // The far end's own does nothing.
            let before = o.place(DVec3::new(0.2, 1.3, 0.1));
            let far = o.far_ring();
            o.rings.list[far].bend = 5.;
            near(o.place(DVec3::new(0.2, 1.3, 0.1)), before);
        }
        // Everything at 50 % is half the Strength.
        let mut o = standing(90.);
        o.rings.list[0].bend = 0.5;
        assert!((degrees(&o, 0., 1.) - 45.).abs() < 1e-6);
        o.rings.list[0].bend = -1.;
        assert!(o.validate().is_err());
    }

    #[test]
    fn amounts_of_bend_leave_no_corner_and_a_new_ring_keeps_them() {
        for origin in [
            BendOrigin::Bottom,
            BendOrigin::Top,
            BendOrigin::CenterC,
            BendOrigin::CenterS,
        ] {
            let mut o = with_turns(standing(150.), &[(0.3, 180.), (0.7, 60.)]);
            o.origin = origin;
            for (ring, bend) in o.rings.list.iter_mut().zip([0.5, 2., 1.5, 0.4]) {
                ring.bend = bend;
            }
            {
                let placer = o.placer();
                for i in 0..1000 {
                    let ends = [i, i + 1].map(|i| f64::from(i) / 1000.);
                    let [a, b] = ends.map(|s| placer.on_curve(s, DVec3::ZERO));
                    assert!((a.distance(b) - 0.002).abs() < 1e-7, "{origin:?} {i}");
                    let [a, b] = ends.map(|s| placer.curve_direction(s));
                    assert!(a.distance(b) < 0.015, "{origin:?} {i}");
                }
            }
            // In the middle of a stretch, clear of the blends beside it.
            let mut plain = standing(90.);
            plain.origin = origin;
            plain.rings.list[0].bend = 0.5;
            plain.rings.list[1].bend = 0.7;
            let was = plain.place(DVec3::new(0.2, 1.9, 0.));
            plain.add_ring(0.4).unwrap();
            plain.set_ring_count(4).unwrap();
            near(plain.place(DVec3::new(0.2, 1.9, 0.)), was);
        }
    }

    #[test]
    fn a_click_finds_its_height_on_an_s() {
        let mut o = with_turns(standing(150.), &[(0.5, 180.)]);
        o.direction = 25.;
        for y in [0.4, 1., 1.5] {
            let p = o.place(DVec3::new(0.1, y, 0.1));
            let moved = o.started_at(p, None).unwrap();
            near(moved.start(), DVec3::Y * y);
            near(moved.area.end(true), DVec3::Y * 2.);
        }
    }

    #[test]
    fn a_turned_ring_shows_what_it_moves() {
        let at = |o: &BendBoxOptions, y: f64| o.for_reach().reach().at(DVec3::new(0.1, y, 0.));
        let mut o = with_turns(standing(0.), &[(0.5, 0.)]);
        assert_eq!([0., 1., 2.].map(|y| at(&o, y)), [0., 1., 0.], "its size");
        o.rings.picked_mut().turn = 90.;
        // It begins to blend in halfway down to the bottom.
        let up = [0., 0.5, 1.25, 2., 3.];
        for origin in [BendOrigin::Bottom, BendOrigin::CenterC] {
            o.origin = origin;
            assert_eq!(up.map(|y| at(&o, y)), [0., 0., 0.5, 1., 1.]);
        }
        o.origin = BendOrigin::Top;
        assert_eq!(up.map(|y| at(&o, 2. - y)), [0., 0., 0.5, 1., 1.]);
        o.origin = BendOrigin::Bottom;
        o.rings.picked_mut().size = 2.;
        assert_eq!([0., 1., 2.].map(|y| at(&o, y)), [0., 1., 1.], "both");
    }

    /// Jason, 2026-12-30: next to nothing at the edge of what bends, so the
    /// rows there don't stretch all at once.
    #[test]
    fn a_falloff_starts_the_bend_softly_and_keeps_its_turn_and_length() {
        for origin in [
            BendOrigin::Bottom,
            BendOrigin::Top,
            BendOrigin::CenterC,
            BendOrigin::CenterS,
        ] {
            let mut o = standing(80.);
            o.origin = origin;
            let ends = [0., 1.].map(|share| o.curve_direction(share));
            (o.rings.list[0].falloff, o.rings.list[1].falloff) = (1., 1.);
            for (share, was) in [0., 1.].into_iter().zip(ends) {
                near(o.curve_direction(share), was);
            }
            // Tighter bit by bit: no step in it at either end.
            let placer = o.placer();
            let turn = |i: i32| {
                let [a, b] = [i, i + 1].map(|i| placer.curve_direction(f64::from(i) / 200.));
                a.angle_between(b).to_degrees()
            };
            let even = 80. / 200.;
            assert!(
                turn(-1) == 0. && turn(0) < even * 0.1,
                "{origin:?} {}",
                turn(0)
            );
            assert!(turn(199) < even * 0.1 && turn(200) == 0., "{origin:?}");
            for i in -1..200 {
                let step = (turn(i + 1) - turn(i)).abs();
                // Center S swaps sides at its middle.
                let swaps = origin == BendOrigin::CenterS && (98..=101).contains(&i);
                assert!(step < even * 0.1 || swaps, "{origin:?} {i}: {step}");
                let [a, b] = [i, i + 1].map(|i| placer.on_curve(f64::from(i) / 200., DVec3::ZERO));
                assert!((a.distance(b) - 0.01).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn the_shading_follows_the_falloff_of_the_bend() {
        let mut o = standing(50.);
        let at = |o: &BendBoxOptions, y: f64| o.for_reach().reach().at(DVec3::new(0.1, y, 0.));
        o.rings.list[0].falloff = 1.;
        assert_eq!([0., 1., 2.].map(|y| at(&o, y)), [0., 0.25, 1.]);
        // A ring added there leaves the bend as it is.
        let before = o.place(DVec3::Y);
        o.rings.add(0.5).unwrap();
        near(o.place(DVec3::Y), before);
    }

    #[test]
    fn past_the_start_nothing_changes_whatever_its_ring_does() {
        for strength in [0., 70.] {
            let mut o = standing(strength);
            for ring in &mut o.rings.list {
                (ring.size, ring.twist) = (0.4, 30.);
            }
            let below = DVec3::new(0.5, -0.1, 0.3);
            let level = DVec3::new(0.5, 0., 0.);
            near(o.place(below), below);
            assert!((o.place(level).length() - 0.2).abs() < 1e-9);
            // Past the far end it follows, as wide as the ring there.
            let wide = o.place(DVec3::new(0.5, 3., 0.)) - o.place(DVec3::Y * 3.);
            assert!((wide.length() - 0.2).abs() < 1e-9);
            o.origin = BendOrigin::Top;
            let above = DVec3::new(0.5, 2.1, 0.3);
            near(o.place(above), above);
            assert!((o.place(below) - below).length() > 0.1);
            // Unlimited has no such end.
            o.mode = BendMode::Unlimited;
            assert!((o.place(above) - above).length() > 0.1);
        }
    }

    #[test]
    fn a_click_moves_the_start_and_keeps_the_far_end() {
        for strength in [0., 70., -200., 300.] {
            let mut o = standing(strength);
            o.direction = 25.;
            o.rings.list[1].size = 0.7;
            o.rings.list[1].twist = 40.;
            // A point near the middle line, 0.5 m up before the bend. Not on
            // the side: 300 degrees folds the box there, and a point where
            // two parts of the mesh meet has no one height.
            let p = o.place(DVec3::new(0.2, 0.5, 0.1));
            let moved = o.started_at(p, None).unwrap();
            near(moved.start(), DVec3::Y * 0.5);
            near(moved.area.end(true), DVec3::Y * 2.);
            assert_eq!((moved.strength, &moved.rings), (strength, &o.rings));
            // Below the box it grows to there.
            let lower = o.started_at(DVec3::new(0.1, -3., 0.), None).unwrap();
            near(lower.start(), DVec3::Y * -3.);
            // At or past the far end there is nothing left to bend.
            assert!(
                o.started_at(o.place(DVec3::new(0.1, 2., 0.)), None)
                    .is_err()
            );
        }
        let mut o = standing(50.);
        o.origin = BendOrigin::Top;
        let p = o.place(DVec3::new(0.3, 1.5, 0.));
        let moved = o.started_at(p, None).unwrap();
        near(moved.start(), DVec3::Y * 1.5);
        near(moved.area.end(false), DVec3::ZERO);
        o.origin = BendOrigin::CenterC;
        let p = o.place(DVec3::new(0.3, 1.5, 0.));
        let moved = o.started_at(p, None).unwrap();
        near(moved.area.center, DVec3::Y * 1.5);
        assert_eq!(moved.area.size, o.area.size);
    }

    #[test]
    fn a_tight_bend_or_a_wide_ring_may_fold() {
        // 1 m wide and 2 m long: the inside runs out at 4 radians.
        assert!(!standing(0.).may_fold());
        assert!(!standing(228.).may_fold());
        assert!(standing(231.).may_fold() && standing(-231.).may_fold());
        let mut o = standing(150.);
        o.rings.list.insert(1, ring(0.5, 1.6, 0.));
        assert!(o.may_fold());
        o.origin = BendOrigin::CenterS;
        assert!(o.may_fold());
        o.rings.list[1].size = 0.5;
        assert!(!o.may_fold());
    }
}
