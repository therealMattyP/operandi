//! Particles (stage 4): plain-data descriptions of particle systems and
//! their emitters, and the per-frame particle state that comes back.
//!
//! A particle system is a cloud of small spheres with a stable id each.
//! Emitters add particles (from a point, a shape, a surface, or from
//! events); forces, gravity and drag move them; they bounce off the rigid
//! bodies (one way: particles don't push bodies yet) and die at the end of
//! their life. Everything random is seeded by the system's seed and the
//! particle's id, so a particle keeps its size, spin and prototype when
//! others die or the run is repeated.
//!
//! Names and defaults are provisional (PHYS-Q13 on the core side).

use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::setup::{Pose, Quat, Vec3};
use crate::values::Values;

/// A particle system's identity: core derives it from the item, in the same
/// number space as bodies and forces (so a force's body list can name it).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ParticleSystemId(pub u64);

/// An emitter's identity, stable like the system's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EmitterId(pub u64);

/// Where an emitter puts new particles, in its own space (its frame's Y is
/// "up": the direction particles leave in).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
#[non_exhaustive]
pub enum EmitterSource {
    /// At the frame's origin.
    Point,
    /// Anywhere inside a sphere.
    Sphere { radius: f32 },
    /// Anywhere inside a box.
    Box { half_extents: Vec3 },
    /// On a disc in the frame's XZ plane.
    Disc { radius: f32 },
    /// On triangles (a mesh's surface, in the frame's space), picked by
    /// area; particles leave along the triangle's normal.
    Surface { triangles: Vec<[Vec3; 3]> },
    /// Where two rigid bodies hit each other at least this hard (N·s);
    /// `rate` is particles per impact.
    Impacts { min_impulse: f32 },
    /// Where particles of a system hit a body; `rate` per hit.
    ParticleHits { system: ParticleSystemId },
    /// Where particles of a system die; `rate` per death.
    ParticleDeaths { system: ParticleSystemId },
    /// Where a constraint breaks (a shattered object's bond cracking);
    /// `rate` per break. Particles start with the broken piece's
    /// velocity times `inherit`.
    Breaks,
    /// Where the elements of `from` (a particle system, cloth, material
    /// body, liquid or the dynamic bodies) have `value` above 0 at the end
    /// of the frame before: `rate × value` particles each, with the
    /// element's velocity times `inherit` and, with `inherit_values`, its
    /// values (element_emit.rs, PHYS-Q49).
    Elements {
        from: crate::rules::RuleTarget,
        value: String,
        #[serde(default = "yes")]
        inherit_values: bool,
    },
    /// On the surface of `water`, over the frame's XZ square of these half
    /// sizes, where its foam is above `threshold` (breaking crests): `rate`
    /// particles a second where all of it foams, leaving along the
    /// surface's normal with the water's velocity times `inherit`
    /// (water_particles.rs).
    Water {
        water: crate::water_float::WaterRef,
        half_extents: [f32; 2],
        threshold: f32,
    },
}

fn yes() -> bool {
    true
}

impl EmitterSource {
    /// Whether it emits on events rather than over time.
    pub fn is_event(&self) -> bool {
        matches!(
            self,
            EmitterSource::Impacts { .. }
                | EmitterSource::ParticleHits { .. }
                | EmitterSource::ParticleDeaths { .. }
                | EmitterSource::Breaks
                | EmitterSource::Elements { .. }
        )
    }
}

/// One emitter of a system.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmitterDesc {
    pub id: EmitterId,
    pub source: EmitterSource,
    /// The emitter's frame in world space at the start frame.
    pub frame: Pose,
    /// Its frame per whole frame from `track_first_frame`, when animated;
    /// substeps blend between frames.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub track: Vec<Pose>,
    #[serde(default)]
    pub track_first_frame: i32,
    /// Particles per second (per event for event sources).
    pub rate: f32,
    /// Its rate per whole frame from `track_first_frame` when keyed (an
    /// animated Emission Rate channel); empty: `rate` throughout.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rates: Vec<f32>,
    /// Particles at once on the first frame it emits.
    #[serde(default)]
    pub burst: u32,
    /// It emits during the steps into frames `start..=end`.
    pub start: i32,
    pub end: i32,
    /// m/s along the frame's Y (or the surface normal), and how much of
    /// it (0 to 1) varies at random.
    pub speed: f32,
    pub speed_random: f32,
    /// The cone around that direction, radians (π: every way).
    pub spread: f32,
    /// How much of the emitter's own motion (0 to 1) particles keep.
    #[serde(default)]
    pub inherit: f32,
    /// Seconds a particle lives (0: until the end), and how much of it (0
    /// to 1) varies.
    pub lifetime: f32,
    pub lifetime_random: f32,
    /// The particle's scale (1: the system's radius), and how much varies.
    pub size: f32,
    pub size_random: f32,
    /// The most a particle spins at birth, rad/s about a random axis.
    pub spin: f32,
    /// Start every particle at a random rotation (else the frame's).
    pub random_rotation: bool,
    /// Simulation values every particle it makes starts with
    /// (values.rs); the rest start at their defaults.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<(String, f32)>,
}

/// A particle system: how its particles move and collide, and its emitters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticleSystemDesc {
    pub id: ParticleSystemId,
    pub emitters: Vec<EmitterDesc>,
    /// Collision radius in metres at scale 1.
    pub radius: f32,
    /// kg at scale 1 (forces in newtons divide by it; it grows with the
    /// cube of the scale).
    pub mass: f32,
    /// How fast the air slows particles, 1/s.
    pub drag: f32,
    /// Drag by size: `drag` is the rate at size 1, and a particle of
    /// size `s` is slowed at `drag / s²`, as air slows a small drop more
    /// than a big one (Stokes). Off, every size is slowed at `drag`.
    pub drag_by_size: bool,
    /// How much of the solver's gravity pulls (1: all).
    pub gravity_scale: f32,
    /// Bounce off bodies (else particles pass through them).
    pub collide: bool,
    pub bounce: f32,
    pub friction: f32,
    /// Friction turns particles (they roll and tumble) instead of only
    /// slowing them. Beyond the spec (⚑), on by default.
    pub roll: bool,
    /// A particle dies when it hits a body.
    pub die_on_hit: bool,
    /// No more particles than this alive at once.
    pub max_particles: u32,
    /// How many prototypes a Replicator picks from; each particle gets an
    /// index below it, seeded by its id.
    pub prototypes: u32,
    pub seed: u64,
    /// Particles push each other apart to their radius times their scale
    /// (each substep, on the processor), so they spread out side by side
    /// instead of passing through each other.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_apart: bool,
    /// Particles push the dynamic bodies they hit back
    /// (`particle_couple.rs`); else bodies don't feel them. Needs
    /// `collide`; runs on the processor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub push_bodies: bool,
}

impl ParticleSystemDesc {
    /// A system with settings that do something visible at metre scale.
    pub fn new(id: ParticleSystemId) -> ParticleSystemDesc {
        ParticleSystemDesc {
            id,
            emitters: Vec::new(),
            radius: 0.05,
            mass: 0.1,
            drag: 0.1,
            drag_by_size: false,
            gravity_scale: 1.0,
            collide: true,
            bounce: 0.3,
            friction: 0.5,
            roll: true,
            die_on_hit: false,
            max_particles: 100_000,
            prototypes: 1,
            seed: 0,
            keep_apart: false,
            push_bodies: false,
        }
    }
}

impl EmitterDesc {
    /// A point emitter shooting up at 2 m/s, 50 a second, living 3 s.
    pub fn new(id: EmitterId, frame: Pose, start: i32, end: i32) -> EmitterDesc {
        EmitterDesc {
            id,
            source: EmitterSource::Point,
            frame,
            track: Vec::new(),
            track_first_frame: start,
            rate: 50.0,
            rates: Vec::new(),
            burst: 0,
            start,
            end,
            speed: 2.0,
            speed_random: 0.2,
            spread: 0.3,
            inherit: 0.0,
            lifetime: 3.0,
            lifetime_random: 0.2,
            size: 1.0,
            size_random: 0.0,
            spin: 0.0,
            random_rotation: false,
            values: Vec::new(),
        }
    }

    /// The frame at a whole frame, held at either end of the track.
    pub(crate) fn frame_at(&self, frame: i32) -> Pose {
        let Some(last) = self.track.len().checked_sub(1) else {
            return self.frame;
        };
        let i = (i64::from(frame) - i64::from(self.track_first_frame)).clamp(0, last as i64);
        self.track[i as usize]
    }

    /// The rate at a whole frame, held at either end of `rates`.
    pub(crate) fn rate_at(&self, frame: i32) -> f32 {
        let Some(last) = self.rates.len().checked_sub(1) else {
            return self.rate;
        };
        let i = (i64::from(frame) - i64::from(self.track_first_frame)).clamp(0, last as i64);
        self.rates[i as usize]
    }
}

/// The particles of one system at the end of a frame: one entry per
/// particle in each list, in id order, plus what the next step needs to
/// carry on exactly (so a frame is also a checkpoint).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParticleFrame {
    pub system: ParticleSystemId,
    pub ids: Vec<u64>,
    pub positions: Vec<Vec3>,
    pub velocities: Vec<Vec3>,
    pub orientations: Vec<Quat>,
    /// rad/s.
    pub spins: Vec<Vec3>,
    /// Scale (1: the system's radius).
    pub scales: Vec<f32>,
    /// Seconds lived, and seconds it lives (0: until the end).
    pub ages: Vec<f32>,
    pub lifetimes: Vec<f32>,
    pub prototypes: Vec<u32>,
    /// The id the next new particle gets.
    pub next_id: u64,
    /// Each timed emitter's part of a particle not yet emitted, in emitter
    /// order.
    pub carry: Vec<(EmitterId, f32)>,
    /// Where particles hit a body and where they died during the step into
    /// this frame (event emitters of the next step read them).
    pub hits: Vec<Vec3>,
    pub deaths: Vec<Vec3>,
    /// Each particle's simulation values (values.rs). Format 2 of the
    /// cache file's particle chunk.
    #[serde(default)]
    pub values: Values,
}

impl ParticleFrame {
    pub fn len(&self) -> usize {
        self.ids.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    /// Keeps the particles `keep` says yes to, in order.
    pub(crate) fn retain(&mut self, keep: &[bool]) {
        fn go<T: Copy>(v: &mut Vec<T>, keep: &[bool]) {
            let mut i = 0;
            v.retain(|_| {
                i += 1;
                keep[i - 1]
            });
        }
        go(&mut self.ids, keep);
        go(&mut self.positions, keep);
        go(&mut self.velocities, keep);
        go(&mut self.orientations, keep);
        go(&mut self.spins, keep);
        go(&mut self.scales, keep);
        go(&mut self.ages, keep);
        go(&mut self.lifetimes, keep);
        go(&mut self.prototypes, keep);
        self.values.retain(keep);
    }
    /// Whether every list has one entry per particle.
    pub(crate) fn is_consistent(&self) -> bool {
        let n = self.ids.len();
        [
            self.positions.len(),
            self.velocities.len(),
            self.orientations.len(),
            self.spins.len(),
            self.scales.len(),
            self.ages.len(),
            self.lifetimes.len(),
            self.prototypes.len(),
        ]
        .iter()
        .all(|&l| l == n)
            && self.values.is_consistent(n)
    }
}

/// Things core may not ask for.
const MAX_RADIUS: f32 = 100.0;
const MAX_RATE: f32 = 1.0e7;
const MAX_ALIVE: u32 = 10_000_000;

fn bad<T>(message: String) -> Result<T> {
    Err(PhysicsError::InvalidSetup(message))
}

fn finite(v: &[f32]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn fraction(v: f32) -> bool {
    (0.0..=1.0).contains(&v)
}

/// Checks a system and its emitters; `known` says whether a system id
/// exists (event emitters name one).
pub(crate) fn validate_system(
    s: &ParticleSystemDesc,
    known: impl Fn(ParticleSystemId) -> bool,
    pose_ok: impl Fn(&Pose) -> bool,
) -> Result<()> {
    let id = s.id.0;
    if !(s.radius > 0.0 && s.radius <= MAX_RADIUS) {
        return bad(format!("particle system {id}: radius must be above 0"));
    }
    if !(s.mass > 0.0 && s.mass.is_finite()) {
        return bad(format!("particle system {id}: mass must be above 0"));
    }
    if !finite(&[s.drag, s.gravity_scale]) || s.drag < 0.0 {
        return bad(format!("particle system {id}: drag is 0 or more"));
    }
    if !fraction(s.bounce) || !(s.friction >= 0.0 && s.friction.is_finite()) {
        return bad(format!(
            "particle system {id}: bounce is 0 to 1, friction 0 or more"
        ));
    }
    if s.max_particles == 0 || s.max_particles > MAX_ALIVE || s.prototypes == 0 {
        return bad(format!(
            "particle system {id}: needs room for a particle and a prototype"
        ));
    }
    let mut ids: Vec<EmitterId> = s.emitters.iter().map(|e| e.id).collect();
    ids.sort();
    if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
        return bad(format!("emitter {} appears twice", w[0].0));
    }
    for e in &s.emitters {
        validate_emitter(e, &known, &pose_ok)?;
    }
    Ok(())
}

fn validate_emitter(
    e: &EmitterDesc,
    known: &impl Fn(ParticleSystemId) -> bool,
    pose_ok: &impl Fn(&Pose) -> bool,
) -> Result<()> {
    let id = e.id.0;
    if !pose_ok(&e.frame) || e.track.iter().any(|p| !pose_ok(p)) {
        return bad(format!("emitter {id} has a bad frame"));
    }
    let rate_ok = |r: f32| (0.0..=MAX_RATE).contains(&r);
    if !rate_ok(e.rate) || !e.rates.iter().all(|&r| rate_ok(r)) || e.end < e.start {
        return bad(format!(
            "emitter {id}: rate is 0 or more and it ends after it starts"
        ));
    }
    let numbers = [
        e.speed,
        e.speed_random,
        e.spread,
        e.inherit,
        e.lifetime,
        e.lifetime_random,
        e.size,
        e.size_random,
        e.spin,
    ];
    if !finite(&numbers)
        || e.lifetime < 0.0
        || e.size <= 0.0
        || e.spin < 0.0
        || ![e.speed_random, e.lifetime_random, e.size_random, e.inherit]
            .into_iter()
            .all(fraction)
        || !(0.0..=std::f32::consts::PI).contains(&e.spread)
    {
        return bad(format!("emitter {id} has a setting out of range"));
    }
    crate::values::validate_given(&e.values, &format!("emitter {id}"))?;
    match &e.source {
        EmitterSource::Sphere { radius } | EmitterSource::Disc { radius }
            if !(*radius >= 0.0 && radius.is_finite()) =>
        {
            bad(format!("emitter {id}: radius is 0 or more"))
        }
        EmitterSource::Box { half_extents } if !finite(half_extents) => {
            bad(format!("emitter {id}: box size isn't finite"))
        }
        EmitterSource::Surface { triangles } if triangles.is_empty() => {
            bad(format!("emitter {id}: the surface has no triangles"))
        }
        EmitterSource::Surface { triangles } if !triangles.iter().flatten().all(|p| finite(p)) => {
            bad(format!("emitter {id}: the surface has a bad point"))
        }
        EmitterSource::ParticleHits { system } | EmitterSource::ParticleDeaths { system }
            if !known(*system) =>
        {
            bad(format!(
                "emitter {id} listens to missing particle system {}",
                system.0
            ))
        }
        EmitterSource::Impacts { min_impulse } if min_impulse.is_nan() || *min_impulse < 0.0 => {
            bad(format!("emitter {id}: min impulse is 0 or more"))
        }
        EmitterSource::Elements { value, .. } if !crate::values::valid_name(value) => bad(format!(
            "emitter {id}: emits by value {value:?}, which needs a name of letters, digits and _"
        )),
        EmitterSource::Water {
            half_extents,
            threshold,
            ..
        } if !finite(half_extents)
            || half_extents.iter().any(|h| *h < 0.0)
            || !(0.0..1.0).contains(threshold) =>
        {
            bad(format!(
                "emitter {id}: its water square must be 0 or more and its foam threshold 0 to under 1"
            ))
        }
        EmitterSource::Water {
            water: crate::water_float::WaterRef::Ocean(o),
            ..
        } => o.validate(),
        _ => Ok(()),
    }
}
