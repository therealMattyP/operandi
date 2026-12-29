//! Whitewater: the spray, foam and bubbles a liquid makes where it
//! breaks, splashes and traps air. A simulation of its own that reads the
//! liquid's frames and never acts back on the liquid: it can be run
//! again over a cached liquid without simulating the liquid again.
//!
//! The method is Ihmsen et al. 2012, "Unified Spray, Foam and Bubbles for
//! Particle-Based Fluids", taken to the liquid's voxels and written
//! fresh. Every liquid voxel gets a trapped-air, a wave-crest and a speed
//! value (whitewater_field.rs), which say how many particles it makes a
//! second. Where a particle is says what it is: spray in the air, which
//! flies and falls; foam at the surface, which rides on the liquid and
//! goes after a while; a bubble under it, which rises and is dragged
//! along.
//!
//! Bodies are in the way: `WhitewaterWorld::bodies` says where they are.
//! None is made in one, liquid against one is not at a surface, spray
//! that reaches one is gone, and foam and bubbles stay before it.
//!
//! A `Simulation` steps the setup's whitewaters after its liquids
//! (whitewater_world.rs) and keeps their frames in its cache and cache
//! file like the liquid's.
//!
//! Its particles are elements like any other's (plan B3): each has an
//! age and simulation values (values.rs) that travel with it, the solver
//! writes its kind into the value [`KIND`] every frame, rules can target
//! it (`RuleTarget::Whitewater`), a smoke source can follow it and an
//! emitter can emit from it. So spray can turn into mist and foam can
//! fall apart by a rule. A whitewater that something else reads is
//! simulated with everything else (`SimSetup::whitewater_reaches_out`).
//!
//! Not there yet: a moving body doesn't push whitewater (what it moves
//! over is gone). All names are provisional.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::flip::{FlipDesc, FlipFrame, FlipId};
use crate::flip_seed::unit;
use crate::setup::Vec3;
use crate::values::Values;
use crate::whitewater_field::{Inside, LiquidField, Potentials};

/// How far out of a moving body a particle it pushes is put, in voxels:
/// so it isn't inside again from rounding.
const PUSH_OUT: f32 = 0.01;
/// A particle further than this out of the liquid, in voxels, is spray.
const SPRAY_FROM: f32 = -0.5;
/// A particle deeper than this in the liquid, in voxels, is a bubble.
const BUBBLE_FROM: f32 = 1.0;
/// Steps a frame: spray and bubbles cross a voxel in more than one.
const STEPS: u32 = 4;

/// kg: what a force that isn't per mass takes a spray droplet or a
/// bubble to weigh, a water droplet of about 1 mm across. *Provisional*.
pub const PARTICLE_MASS: f32 = 5.0e-7;

/// The value the solver writes on every whitewater particle at the end
/// of each frame: 0 spray, 1 foam, 2 bubble ([`WhitewaterKind::number`]).
/// A rule that sets it is overwritten in the next frame; the particle's
/// place in the liquid says what it is. *Provisional* (PHYS-Q27).
pub const KIND: &str = "kind";

/// The value that sizes a shown whitewater particle (1: as made; 0 hides
/// it), the same name a particle's shown size goes by. New particles get
/// it from [`WhitewaterDesc::size`]; a rule may change it. Only the look
/// changes: the solver never reads it.
pub const SCALE: &str = "scale";

/// The value that says how far below the liquid's surface a whitewater
/// particle is, in metres: 0 at the surface, below 0 in the air. It
/// reaches only a few voxels either way ([`DEPTH_REACH`]); further away
/// it reads that limit. Written each frame, and only for a whitewater
/// whose rules read it. *Provisional* (PHYS-Q27).
pub const DEPTH: &str = "depth";

/// How many voxels of the liquid [`DEPTH`] reaches either way.
pub const DEPTH_REACH: f32 = crate::whitewater_field::REACH as f32 + 0.5;

/// What a whitewater particle is now. It changes as the particle moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WhitewaterKind {
    /// In the air: flies and falls.
    Spray,
    /// At the surface: rides on the liquid and goes after its lifetime.
    Foam,
    /// Under the surface: rises and is dragged along by the liquid.
    Bubble,
}

impl WhitewaterKind {
    /// What [`KIND`] holds for it.
    pub fn number(self) -> f32 {
        match self {
            WhitewaterKind::Spray => 0.0,
            WhitewaterKind::Foam => 1.0,
            WhitewaterKind::Bubble => 2.0,
        }
    }
}

/// Names one whitewater of a setup.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct WhitewaterId(pub u64);

/// The most particles one whitewater may be told to hold.
pub const MAX_WHITEWATER_PARTICLES: u32 = 16_000_000;

/// How a liquid makes whitewater.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WhitewaterDesc {
    pub id: WhitewaterId,
    /// The liquid it is made from.
    pub liquid: FlipId,
    /// Particles a liquid voxel makes a second where it traps air, and at
    /// a wave crest, each at its full strength and the full speed.
    pub trapped_air_rate: f32,
    pub wave_crest_rate: f32,
    /// m/s: how hard the liquid has to run into itself for any trapped
    /// air, and for all of it.
    pub trapped_air_range: [f32; 2],
    /// How sharp a crest has to be for any whitewater, and for all of it
    /// (0 is flat, about 3 the edge of a thin sheet).
    pub wave_crest_range: [f32; 2],
    /// m/s: the liquid's speed below which it makes none, and from which
    /// it makes all.
    pub speed_range: [f32; 2],
    /// Seconds foam lasts, the shortest and the longest; slow liquid
    /// makes the short-lived kind.
    pub foam_lifetime: [f32; 2],
    /// How hard bubbles rise: times gravity, against it.
    pub buoyancy: f32,
    /// 1/s: how fast a bubble takes on the liquid's velocity.
    pub bubble_drag: f32,
    /// 1/s: how fast the air slows spray.
    pub spray_drag: f32,
    /// No more particles are made past this many.
    pub max_particles: u32,
    /// Tells this whitewater's random numbers from another's.
    pub seed: u64,
    /// A new particle's shown size (1: as made), written into its
    /// [`SCALE`] value; `size_random` (0 to 1) is how much less or more
    /// each gets, picked by chance. Left out of the setup at 1 and 0, so
    /// older setups keep their hash.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub size: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size_random: f32,
}

fn one() -> f32 {
    1.0
}

fn is_one(v: &f32) -> bool {
    *v == 1.0
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl Default for WhitewaterDesc {
    /// Provisional values, set by eye on a dam break.
    fn default() -> Self {
        WhitewaterDesc {
            id: WhitewaterId(0),
            liquid: FlipId(0),
            trapped_air_rate: 200.0,
            wave_crest_rate: 200.0,
            trapped_air_range: [4.0, 16.0],
            wave_crest_range: [0.5, 2.5],
            speed_range: [0.5, 3.0],
            foam_lifetime: [1.0, 4.0],
            buoyancy: 2.0,
            bubble_drag: 12.0,
            spray_drag: 0.1,
            max_particles: 2_000_000,
            seed: 0,
            size: 1.0,
            size_random: 0.0,
        }
    }
}

impl WhitewaterDesc {
    /// What is wrong with the values, if anything.
    pub(crate) fn problem(&self) -> Option<String> {
        let range = |name: &str, [low, high]: [f32; 2]| {
            let fine = low.is_finite() && high.is_finite() && low >= 0.0 && high >= low;
            (!fine).then(|| format!("{name} must go from a value of 0 or more up"))
        };
        let rate = |name: &str, v: f32| {
            (!(v.is_finite() && v >= 0.0)).then(|| format!("{name} must be 0 or more"))
        };
        rate("the trapped air rate", self.trapped_air_rate)
            .or_else(|| rate("the wave crest rate", self.wave_crest_rate))
            .or_else(|| range("the trapped air range", self.trapped_air_range))
            .or_else(|| range("the wave crest range", self.wave_crest_range))
            .or_else(|| range("the speed range", self.speed_range))
            .or_else(|| range("the foam lifetime", self.foam_lifetime))
            .or_else(|| rate("the bubble drag", self.bubble_drag))
            .or_else(|| rate("the spray drag", self.spray_drag))
            .or_else(|| {
                (!self.buoyancy.is_finite()).then(|| "the buoyancy must be a number".to_owned())
            })
            .or_else(|| rate("the size", self.size))
            .or_else(|| {
                (!(0.0..=1.0).contains(&self.size_random))
                    .then(|| "the size random must be from 0 to 1".to_owned())
            })
            .or_else(|| {
                (self.max_particles > MAX_WHITEWATER_PARTICLES).then(|| {
                    format!("at most {MAX_WHITEWATER_PARTICLES} particles can be asked for")
                })
            })
    }
}

/// A liquid's whitewater at the end of one frame, in id order. It is the
/// whole state: the next frame is stepped from it and the liquid's frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WhitewaterFrame {
    pub whitewater: WhitewaterId,
    pub ids: Vec<u64>,
    /// World space.
    pub positions: Vec<Vec3>,
    /// m/s.
    pub velocities: Vec<Vec3>,
    pub kinds: Vec<WhitewaterKind>,
    /// Seconds each particle still lasts as foam.
    pub lifetimes: Vec<f32>,
    /// Seconds since each particle was made (`age` in rules).
    pub ages: Vec<f32>,
    /// The particles' simulation values (values.rs), [`KIND`] among them.
    pub values: Values,
    /// The id the next new particle gets.
    pub next_id: u64,
}

impl WhitewaterFrame {
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// How many particles are of `kind`.
    pub fn count(&self, kind: WhitewaterKind) -> usize {
        self.kinds.iter().filter(|&&k| k == kind).count()
    }

    /// Whether every list has an entry for every particle (a frame read
    /// from a file may not).
    pub(crate) fn is_consistent(&self) -> bool {
        let n = self.ids.len();
        self.positions.len() == n
            && self.velocities.len() == n
            && self.kinds.len() == n
            && self.lifetimes.len() == n
            && self.ages.len() == n
            && self.values.is_consistent(n)
    }

    fn push(
        &mut self,
        (position, velocity): (Vec3, Vec3),
        (kind, lifetime): (WhitewaterKind, f32),
        given: &[(String, f32)],
    ) {
        let n = self.len();
        self.ids.push(self.next_id);
        self.next_id += 1;
        self.positions.push(position);
        self.velocities.push(velocity);
        self.kinds.push(kind);
        self.lifetimes.push(lifetime);
        self.ages.push(0.0);
        self.values.push(n, given);
    }

    /// Writes every particle's kind into [`KIND`].
    pub(crate) fn mark_kinds(&mut self) {
        let n = self.len();
        if n == 0 && self.values.get(KIND).is_none() {
            return;
        }
        let kinds = self.values.channel_mut(KIND, n);
        for (k, kind) in kinds.iter_mut().zip(&self.kinds) {
            *k = kind.number();
        }
        // A rule reads 1 for a particle shown as made; one that sets the
        // size of some leaves the others as they are.
        if self.values.get(SCALE).is_none() {
            self.values.channel_mut(SCALE, n).fill(1.0);
        }
    }

    /// Takes out the particles whose `remove` is above 0.5.
    pub(crate) fn remove_marked(&mut self) {
        let Some(marks) = self.values.get(crate::values::REMOVE) else {
            return;
        };
        let keep: Vec<bool> = marks.iter().map(|&m| m <= 0.5).collect();
        if keep.contains(&false) {
            self.retain(&keep);
        }
    }

    /// Keeps the particles `keep` holds true for, in order.
    fn retain(&mut self, keep: &[bool]) {
        fn of<T>(list: &mut Vec<T>, keep: &[bool]) {
            let mut at = 0;
            list.retain(|_| {
                at += 1;
                keep[at - 1]
            });
        }
        of(&mut self.ids, keep);
        of(&mut self.positions, keep);
        of(&mut self.velocities, keep);
        of(&mut self.kinds, keep);
        of(&mut self.lifetimes, keep);
        of(&mut self.ages, keep);
        self.values.retain(keep);
    }
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// From 0 at `range[0]` to 1 at `range[1]` and past it (the paper's Φ).
fn ramp(value: f32, range: [f32; 2]) -> f32 {
    let [low, high] = range;
    if high <= low {
        return if value >= high { 1.0 } else { 0.0 };
    }
    ((value - low) / (high - low)).clamp(0.0, 1.0)
}

fn kind_at(depth: f32) -> WhitewaterKind {
    if depth < SPRAY_FROM {
        WhitewaterKind::Spray
    } else if depth < BUBBLE_FROM {
        WhitewaterKind::Foam
    } else {
        WhitewaterKind::Bubble
    }
}

/// The box whitewater lives in: the liquid's domain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WhitewaterDomain {
    /// The corners in world space.
    pub min: Vec3,
    pub max: Vec3,
    /// Which walls are closed, in the order −X, +X, −Y, +Y, −Z, +Z. Foam
    /// and bubbles stay inside a closed wall and are gone through an
    /// open one; spray is gone at either (it lands there).
    pub closed_walls: [bool; 6],
}

impl From<&FlipDesc> for WhitewaterDomain {
    fn from(liquid: &FlipDesc) -> Self {
        WhitewaterDomain {
            min: liquid.domain_min,
            max: liquid.domain_max,
            closed_walls: liquid.closed_walls,
        }
    }
}

impl WhitewaterDomain {
    /// Keeps a particle that moved in the box; false when it is gone.
    fn hold(&self, p: &mut Vec3, v: &mut Vec3, kind: WhitewaterKind) -> bool {
        for a in 0..3 {
            let (low, high) = (p[a] < self.min[a], p[a] > self.max[a]);
            if !low && !high {
                continue;
            }
            let wall = 2 * a + usize::from(high);
            if kind == WhitewaterKind::Spray || !self.closed_walls[wall] {
                return false;
            }
            p[a] = if low { self.min[a] } else { self.max[a] };
            // Not further into the wall.
            if (v[a] < 0.0) == low {
                v[a] = 0.0;
            }
        }
        true
    }
}

/// True for a world point inside a body (`WhitewaterWorld::bodies`).
pub type WhitewaterBodies<'a> = Inside<'a>;

/// The forces that push whitewater, and what Flow forces read.
#[derive(Clone, Copy)]
pub(crate) struct WhitewaterForces<'a> {
    pub field: &'a crate::forces::ForceField,
    pub air: &'a crate::rule_fields::Fields<'a>,
    /// The whitewater's id, which a force's list may name.
    pub id: WhitewaterId,
}

/// Where a body that moves meets a whitewater particle: a point on its
/// surface, the way out there, and how fast the body moves there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyPush {
    pub surface: Vec3,
    pub normal: Vec3,
    pub velocity: Vec3,
}

/// For a world point inside a body that moves: where it is pushed out.
pub type WhitewaterPush<'a> = dyn Fn(Vec3) -> Option<BodyPush> + Sync + 'a;

/// Where the way between two world points first meets a body's surface:
/// the surface's normal there, facing the first point.
pub type WhitewaterCrossing<'a> = dyn Fn(Vec3, Vec3) -> Option<Vec3> + Sync + 'a;

/// What whitewater moves in beside the liquid.
#[derive(Clone, Copy)]
pub struct WhitewaterWorld<'a> {
    /// The liquid's box and walls.
    pub domain: WhitewaterDomain,
    /// The liquid's gravity, m/s².
    pub gravity: Vec3,
    /// Where the bodies are at the end of the frame, `None` without any.
    /// It is asked once for every voxel of the liquid's box and once or
    /// twice for every particle that moves, from many threads.
    pub bodies: Option<&'a WhitewaterBodies<'a>>,
    /// Where a moving body pushes a particle it moves into; `None`
    /// leaves the particle to `bodies` (spray is gone, foam and bubbles
    /// stay before it).
    pub push: Option<&'a WhitewaterPush<'a>>,
    /// Where a particle's way through a step meets a body's surface: a
    /// thin wall it would have gone through. `None` leaves it to
    /// `bodies`.
    pub crosses: Option<&'a WhitewaterCrossing<'a>>,
    /// Forces on spray and bubbles (foam rides the liquid).
    pub(crate) forces: Option<WhitewaterForces<'a>>,
    /// Whether to write each particle's [`DEPTH`] value.
    pub read_depth: bool,
}

impl WhitewaterWorld<'_> {
    /// A world without bodies.
    pub fn new(domain: WhitewaterDomain, gravity: Vec3) -> WhitewaterWorld<'static> {
        WhitewaterWorld {
            domain,
            gravity,
            bodies: None,
            push: None,
            crosses: None,
            forces: None,
            read_depth: false,
        }
    }
}

/// The liquid's values where its particles are: per liquid voxel, the
/// mean of each value of the particles in it. New whitewater takes the
/// values of the voxel it is made in.
struct VoxelValues {
    names: Vec<String>,
    /// Per voxel with particles, its means in `names` order.
    means: std::collections::HashMap<usize, Vec<f32>>,
}

impl VoxelValues {
    /// `None` when the liquid has no values a new particle may take
    /// (the names solvers write and `remove` stay behind).
    fn new(liquid: &FlipFrame, field: &LiquidField) -> Option<VoxelValues> {
        let channels: Vec<&crate::values::Channel> = (liquid.values.channels.iter())
            .filter(|c| c.name != crate::values::REMOVE && crate::values::valid_name(&c.name))
            .filter(|c| c.data.len() == liquid.positions.len())
            .collect();
        if channels.is_empty() {
            return None;
        }
        let mut sums: std::collections::HashMap<usize, (f32, Vec<f32>)> = Default::default();
        for (k, p) in liquid.positions.iter().enumerate() {
            let Some(i) = field.voxel_of(*p) else {
                continue;
            };
            let (count, sum) = sums.entry(i).or_insert((0.0, vec![0.0; channels.len()]));
            *count += 1.0;
            for (s, c) in sum.iter_mut().zip(&channels) {
                *s += c.data[k];
            }
        }
        let means = (sums.into_iter())
            .map(|(i, (count, sum))| (i, sum.into_iter().map(|s| s / count).collect()))
            .collect();
        Some(VoxelValues {
            names: channels.iter().map(|c| c.name.clone()).collect(),
            means,
        })
    }

    /// The values a particle made in voxel `i` takes (none where no
    /// liquid particle is, under a narrow band).
    fn at(&self, i: usize) -> Vec<(String, f32)> {
        self.means.get(&i).map_or_else(Vec::new, |m| {
            self.names.iter().cloned().zip(m.iter().copied()).collect()
        })
    }
}

/// What a step needs beside the particles.
struct Around<'a> {
    desc: &'a WhitewaterDesc,
    field: Option<&'a LiquidField>,
    world: &'a WhitewaterWorld<'a>,
    values: Option<VoxelValues>,
}

impl Around<'_> {
    /// Moves one particle through `h` seconds; false when it is gone.
    fn step(
        &self,
        (h, push): (f32, Vec3),
        p: &mut Vec3,
        v: &mut Vec3,
        kind: &mut WhitewaterKind,
        life: &mut f32,
    ) -> bool {
        let from = *p;
        let depth = self.field.map(|f| f.depth_at(*p));
        let carried = self.field.and_then(|f| f.velocity_at(*p));
        *kind = match (depth, carried) {
            (Some(depth), Some(_)) => kind_at(depth),
            _ => WhitewaterKind::Spray,
        };
        match (*kind, carried) {
            (WhitewaterKind::Foam, Some(liquid)) => {
                *v = liquid;
                *life -= h;
            }
            // Drag is taken at the end of the step: stable however big
            // the step, and plain arithmetic, the same on every machine.
            (WhitewaterKind::Bubble, Some(liquid)) => {
                let pull = self.desc.bubble_drag * h;
                *v = [0, 1, 2].map(|a| {
                    let risen = v[a] - self.desc.buoyancy * self.world.gravity[a] * h + push[a];
                    (risen + pull * liquid[a]) / (1.0 + pull)
                });
            }
            _ => {
                let slow = 1.0 + self.desc.spray_drag * h;
                *v = [0, 1, 2].map(|a| (v[a] + self.world.gravity[a] * h + push[a]) / slow);
            }
        }
        for a in 0..3 {
            p[a] += v[a] * h;
        }
        *life > 0.0
            && p.iter().chain(v.iter()).all(|c| c.is_finite())
            && self.world.domain.hold(p, v, *kind)
            && self.out_of_bodies(from, p, v, *kind)
    }

    /// Keeps a particle that moved from `from` out of the bodies; false
    /// when it is gone. Spray is gone in a body (it lands on it), and so
    /// is what a body has moved over. Foam and bubbles stay where they
    /// were before it.
    fn out_of_bodies(&self, from: Vec3, p: &mut Vec3, v: &mut Vec3, kind: WhitewaterKind) -> bool {
        let Some(inside) = self.world.bodies.filter(|inside| inside(*p)) else {
            return self.not_through(from, p, v, kind);
        };
        if let Some(out) = self.world.push.and_then(|push| push(*p)) {
            // A moving body pushes it ahead: on its surface, moving with
            // it, and sliding along it as it did.
            let relative = [0, 1, 2].map(|a| v[a] - out.velocity[a]);
            let into = dot(relative, out.normal).min(0.0);
            let lift = PUSH_OUT * self.field.map_or(0.01, |f| f.voxel_size());
            *p = [0, 1, 2].map(|a| out.surface[a] + out.normal[a] * lift);
            *v = [0, 1, 2].map(|a| v[a] - into * out.normal[a]);
            return p.iter().chain(v.iter()).all(|c| c.is_finite());
        }
        if kind == WhitewaterKind::Spray || inside(from) {
            return false;
        }
        *p = from;
        *v = [0.0; 3];
        true
    }

    /// Keeps a particle that moved from `from` to `p` from going through
    /// a body's thin wall; false when it is gone. Spray lands on the
    /// wall and is gone; foam and bubbles slide along it, or stay before
    /// it where sliding would take them through too.
    fn not_through(&self, from: Vec3, p: &mut Vec3, v: &mut Vec3, kind: WhitewaterKind) -> bool {
        let Some(crosses) = self.world.crosses else {
            return true;
        };
        let Some(normal) = crosses(from, *p) else {
            return true;
        };
        if kind == WhitewaterKind::Spray {
            return false;
        }
        let way = [0, 1, 2].map(|a| p[a] - from[a]);
        let (into, against) = (dot(way, normal).min(0.0), dot(*v, normal).min(0.0));
        let slid = [0, 1, 2].map(|a| from[a] + way[a] - into * normal[a]);
        *p = if crosses(from, slid).is_some() {
            from
        } else {
            slid
        };
        *v = [0, 1, 2].map(|a| v[a] - against * normal[a]);
        true
    }

    /// Moves every particle through a frame of `dt` seconds into `frame`
    /// and drops the ones that are gone.
    fn advect(&self, dt: f32, frame: i32, state: &mut WhitewaterFrame) {
        let h = dt / STEPS as f32;
        for age in &mut state.ages {
            *age += dt;
        }
        let mut keep = vec![true; state.len()];
        for k in 0..STEPS {
            let t = (k + 1) as f32 / STEPS as f32;
            let pushes = self.pushes(state, (frame, t, h), &keep);
            (
                &mut state.positions,
                &mut state.velocities,
                &mut state.kinds,
                &mut state.lifetimes,
                &mut keep,
            )
                .into_par_iter()
                .enumerate()
                .filter(|(_, (_, _, _, _, alive))| **alive)
                .for_each(|(i, (p, v, kind, life, alive))| {
                    let push = pushes.get(i).copied().unwrap_or([0.0; 3]);
                    *alive = self.step((h, push), p, v, kind, life);
                });
        }
        if keep.iter().any(|&k| !k) {
            state.retain(&keep);
        }
    }

    /// The forces' velocity change on each particle in one substep of
    /// `h` seconds ending `t` through the step into `frame`; empty
    /// without forces. Foam rides the liquid and is left alone.
    fn pushes(
        &self,
        state: &WhitewaterFrame,
        (frame, t, h): (i32, f32, f32),
        keep: &[bool],
    ) -> Vec<Vec3> {
        let Some(forces) = self
            .world
            .forces
            .filter(|f| f.field.reaches(crate::setup::BodyId(f.id.0)))
        else {
            return Vec::new();
        };
        let probes: Vec<crate::forces::Probe> = (0..state.len())
            .map(|i| crate::forces::Probe {
                id: crate::setup::BodyId(forces.id.0),
                com: state.positions[i],
                origin: state.positions[i],
                rotation: crate::setup::IDENTITY_QUAT,
                linear: state.velocities[i],
                angular: [0.0; 3],
                mass: PARTICLE_MASS,
            })
            .collect();
        let values = (!state.values.is_empty()).then_some(&state.values);
        let pushes = forces
            .field
            .pushes_on_points(&probes, (values, forces.air), frame, t, h);
        (pushes.iter().enumerate())
            .map(|(i, push)| {
                let pushed = keep[i] && state.kinds[i] != WhitewaterKind::Foam;
                if pushed { push.linear } else { [0.0; 3] }
            })
            .collect()
    }

    /// How many particles liquid voxel `i` at `c` makes in `dt` seconds,
    /// before the part of one is rounded by chance, and how lively the
    /// liquid is there (0 to 1).
    fn made(&self, field: &LiquidField, i: usize, c: [usize; 3], dt: f32) -> (f32, f32) {
        let Potentials {
            trapped_air,
            wave_crest,
            speed,
        } = field.potentials(i, c);
        let d = self.desc;
        let lively = ramp(speed, d.speed_range);
        let rate = d.trapped_air_rate * ramp(trapped_air, d.trapped_air_range)
            + d.wave_crest_rate * ramp(wave_crest, d.wave_crest_range);
        (lively * rate * dt * field.fill(i), lively)
    }

    /// Makes the frame's new particles, voxel by voxel in order, until
    /// the most allowed is reached. `frame` tells this frame's random
    /// numbers from the others'.
    fn emit(&self, dt: f32, frame: u64, state: &mut WhitewaterFrame) {
        let Some(field) = self.field else {
            return;
        };
        let mut makers: Vec<(usize, [usize; 3], f32, f32)> = field
            .liquid_voxels()
            .filter_map(|(i, c)| {
                let (count, lively) = self.made(field, i, c, dt);
                (count > 0.0).then_some((i, c, count, lively))
            })
            .collect();
        makers.sort_unstable_by_key(|m| m.0);
        let most = self.desc.max_particles as usize;
        let dx = field.voxel_size();
        let [life_min, life_max] = self.desc.foam_lifetime;
        for (i, c, count, lively) in makers {
            let [x, y, z] = field.lattice_key(c);
            let chance = |n: u64, what: u64| unit(&[self.desc.seed, frame, x, y, z, n, what]);
            let whole = count.floor() as u64 + u64::from(chance(0, 0) < count.fract());
            let corner = field.corner(c);
            let liquid = field.velocity(i);
            let mut given = self.values.as_ref().map_or_else(Vec::new, |v| v.at(i));
            // The particle's own size, not the liquid's.
            given.retain(|(name, _)| name != SCALE);
            let sized = self.desc.size != 1.0
                || self.desc.size_random != 0.0
                || state.values.get(SCALE).is_some();
            for n in 1..=whole {
                if state.len() >= most {
                    return;
                }
                // Somewhere in the voxel, and along the liquid's way
                // through this frame, so a fast voxel leaves no rows.
                let along = chance(n, 4) * dt;
                let position =
                    [0, 1, 2].map(|a| corner[a] + chance(n, a as u64 + 1) * dx + liquid[a] * along);
                let lifetime = life_min + chance(n, 5) * lively * (life_max - life_min);
                if self.world.bodies.is_some_and(|inside| inside(position)) {
                    continue;
                }
                // Not on the far side of a thin wall from the voxel's
                // liquid, as where a glass's wall goes through the voxel.
                let held = field.centre(i);
                if (self.world.crosses).is_some_and(|crosses| crosses(held, position).is_some()) {
                    continue;
                }
                // The way along the liquid can end past a wall: there
                // the particle does what one that moved there does.
                let kind = kind_at(field.depth_at(position));
                let (mut position, mut velocity) = (position, liquid);
                if !self.world.domain.hold(&mut position, &mut velocity, kind) {
                    continue;
                }
                if sized {
                    let off = self.desc.size_random * (2.0 * chance(n, 6) - 1.0);
                    let size = (self.desc.size * (1.0 + off)).max(0.0);
                    match given.iter_mut().find(|(name, _)| name == SCALE) {
                        Some(g) => g.1 = size,
                        None => given.push((SCALE.to_owned(), size)),
                    }
                }
                state.push((position, velocity), (kind, lifetime.max(1.0e-3)), &given);
            }
        }
    }
}

/// Steps `state` through one frame of `dt` seconds over the liquid frame
/// `liquid` (the frame the liquid has at the end of it): moves the
/// particles there are, then makes the new ones.
///
/// `world` is the liquid's box, walls and gravity, and the bodies as
/// they are at the end of the frame. `frame` is the frame's number: with
/// `desc.seed` it makes the run's random numbers, so the same frames give
/// the same whitewater on every machine.
pub fn whitewater_step(
    desc: &WhitewaterDesc,
    liquid: &FlipFrame,
    world: &WhitewaterWorld<'_>,
    dt: f32,
    frame: i32,
    state: &mut WhitewaterFrame,
) {
    let bounds = [world.domain.min, world.domain.max];
    let field = LiquidField::new(liquid, bounds, world.bodies);
    let values = field.as_ref().and_then(|f| VoxelValues::new(liquid, f));
    let around = Around {
        desc,
        field: field.as_ref(),
        world,
        values,
    };
    around.advect(dt, frame, state);
    around.emit(dt, frame as u64, state);
    if world.read_depth {
        mark_depths(field.as_ref(), liquid, state);
    }
}

/// Writes each particle's [`DEPTH`]: how far below the liquid's surface
/// it is, in metres, within [`DEPTH_REACH`] voxels. Without any liquid
/// every particle is that far up in the air.
fn mark_depths(field: Option<&LiquidField>, liquid: &FlipFrame, state: &mut WhitewaterFrame) {
    let n = state.len();
    let positions = &state.positions;
    let depths = state.values.channel_mut(DEPTH, n);
    match field {
        Some(f) => {
            let dx = f.voxel_size();
            for (d, &p) in depths.iter_mut().zip(positions) {
                *d = f.depth_at(p).clamp(-DEPTH_REACH, DEPTH_REACH) * dx;
            }
        }
        None => depths.fill(-DEPTH_REACH * liquid.voxel_size.max(0.0)),
    }
}
