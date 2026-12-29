//! Particles (physics stage 4, core side): the Particles item, a mesh
//! item whose points the simulation fills, and the Particle Emitter, a
//! locator whose place and turn are where particles start and which way
//! they leave (its Y axis).
//!
//! The Particles item's own mesh stays as it is in the document (empty
//! when it was added). At any frame a solver has simulated, the shown
//! scene (`meshops/evaluate.rs`) replaces it with one point per particle,
//! carrying the maps a Replicator reads: rotation, scale, a stable id per
//! particle and, with several prototypes, which one each particle shows.
//! So a Replicator whose Point Source is a Particles item puts a copy of
//! its prototype on every particle (stones on particles).
//!
//! Scene data only, like `physics_items.rs`: it saves, loads and undoes
//! whether or not the build links the solver. Every name, default and
//! range here is Operandi's own and *provisional* until the Dynamics
//! behaviour spec lands (PHYS-Q13 in docs/SPECIFICATION_QUESTIONS.md).
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};

use crate::locator::LocatorKind;
use crate::physics_items::PhysicsData;
use crate::physics_values::GivenValues;
use crate::replicator::{ID_MAP, MEMBER_MAP, ROTATION_MAP, SCALE_MAP};
use crate::scene::{Item, Scene, Transform};
use crate::{Mesh, MeshSlot, Result, TypedMap};

/// A new Particles item's name base.
pub const PARTICLES_NAME: &str = "Particles";
/// A new emitter's name base.
pub const EMITTER_NAME: &str = "Particle Emitter";
/// Metres: radii, extents.
pub const SIZE_LIMIT: f64 = 100.0;
/// Particles per second (or per event).
pub const RATE_LIMIT: f64 = 1.0e7;
/// The most particles one system keeps alive at once.
pub const MAX_ALIVE: u32 = 10_000_000;
/// The most prototypes a system picks from.
pub const MAX_PROTOTYPES: u32 = 1024;
/// m/s, emission speeds.
pub const SPEED_LIMIT: f64 = 1.0e4;
/// Seconds, lifetimes.
pub const LIFETIME_LIMIT: f64 = 1.0e6;

/// A particle system's settings (`PhysicsData::Particles` on a mesh item).
/// SI units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ParticleSystem {
    /// The Dynamics Solver it belongs to; `None` is the scene's first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solver: Option<u64>,
    /// Switched off without deleting it.
    pub enabled: bool,
    /// Collision radius of a particle at size 1, metres.
    pub radius: f64,
    /// kg at size 1 (forces in newtons divide by it).
    pub mass: f64,
    /// How fast the air slows particles, 1/s.
    pub drag: f64,
    /// Drag is the rate at size 1 and a particle of size `s` is slowed at
    /// Drag / s², as air slows a small drop more than a big one; off,
    /// every size is slowed alike (scene feature `particle_drag_by_size`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drag_by_size: bool,
    /// How much of the solver's gravity pulls (1: all of it).
    pub gravity_scale: f64,
    /// Bounce off bodies; off, particles pass through them.
    pub collide: bool,
    /// 0 (none) to 1 (keeps all its speed).
    pub bounce: f64,
    pub friction: f64,
    /// Friction turns particles (they roll) instead of only slowing them.
    pub roll: bool,
    /// A particle dies when it hits a body.
    pub die_on_hit: bool,
    pub max_particles: u32,
    /// How many prototypes a Replicator picks from (each particle gets one
    /// at random, by its id).
    pub prototypes: u32,
    pub seed: u32,
    /// Particles push each other apart to their size (native version
    /// 165), so they spread out side by side.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_apart: bool,
    /// Particles push the Dynamic bodies they hit back (native version
    /// 196); off, bodies don't feel them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub push_bodies: bool,
    /// How big the viewport draws the particles, times their size
    /// (native version 171). Only the drawing: the simulation doesn't
    /// read it, so changing it keeps the cache.
    #[serde(skip_serializing_if = "is_one")]
    pub display_size: f64,
    /// Shows the particles in colours by a value (only the drawing).
    #[serde(skip_serializing_if = "crate::physics_point_values::ColorByValue::is_default")]
    pub color_by: Box<crate::physics_point_values::ColorByValue>,
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn is_true(v: &bool) -> bool {
    *v
}

/// The most Crest Foam can be: at full foam (1) nothing would emit.
pub const MAX_CREST_FOAM: f64 = 0.99;

/// A new Water Crests emitter's Crest Foam.
pub const CREST_FOAM: f64 = 0.3;

fn is_crest_foam(v: &f64) -> bool {
    *v == CREST_FOAM
}

/// The smallest and largest Display Size.
pub const DISPLAY_SIZE_RANGE: (f64, f64) = (0.01, 100.0);

impl Default for ParticleSystem {
    fn default() -> Self {
        Self {
            solver: None,
            enabled: true,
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
            display_size: 1.0,
            color_by: Default::default(),
        }
    }
}

/// Where an emitter puts new particles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EmitterShape {
    /// At the emitter's origin.
    #[default]
    Point,
    /// Anywhere inside a sphere of Size X radius.
    Sphere,
    /// Anywhere inside a box of Size (half sizes).
    Box,
    /// On a disc of Size X radius in the emitter's XZ plane.
    Disc,
    /// On the polygons of a mesh item (Surface), leaving along their
    /// normals; the mesh's own place and turn are the frame.
    Surface,
    /// Where two rigid bodies hit each other at least Min Impulse hard;
    /// Rate is particles per impact.
    Impacts,
    /// Where particles of a system (Event System) hit a body.
    Hits,
    /// Where particles of a system (Event System) die.
    Deaths,
    /// Where a Dynamics Constraint breaks (a shattered object's bonds
    /// cracking); Rate is particles per break, starting with the broken
    /// piece's motion times Inherit.
    Breaks,
    /// Where the elements of an item (Event Source: a Particles item, a
    /// cloth, a Material Body, a dynamic body, or the Dynamics Solver for
    /// all its dynamic bodies) have the value Emit by Value names above 0;
    /// Rate is particles per element and unit of that value (native
    /// version 192, PHYS-Q49).
    Elements,
    /// On the sea of a mesh item with an Ocean op (Surface), over the
    /// emitter's X–Z square of Size half sizes, where the sea foams more
    /// than Crest Foam (breaking crests): Rate particles a second where
    /// all of it foams, leaving along the water's normal with its motion
    /// times Inherit (spray and foam).
    Crests,
}

impl EmitterShape {
    pub const ALL: [EmitterShape; 11] = [
        EmitterShape::Point,
        EmitterShape::Sphere,
        EmitterShape::Box,
        EmitterShape::Disc,
        EmitterShape::Surface,
        EmitterShape::Impacts,
        EmitterShape::Hits,
        EmitterShape::Deaths,
        EmitterShape::Breaks,
        EmitterShape::Elements,
        EmitterShape::Crests,
    ];
    pub fn word(self) -> &'static str {
        match self {
            EmitterShape::Point => "point",
            EmitterShape::Sphere => "sphere",
            EmitterShape::Box => "box",
            EmitterShape::Disc => "disc",
            EmitterShape::Surface => "surface",
            EmitterShape::Impacts => "impacts",
            EmitterShape::Hits => "hits",
            EmitterShape::Deaths => "deaths",
            EmitterShape::Breaks => "breaks",
            EmitterShape::Elements => "elements",
            EmitterShape::Crests => "crests",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            EmitterShape::Point => "Point",
            EmitterShape::Sphere => "Sphere",
            EmitterShape::Box => "Box",
            EmitterShape::Disc => "Disc",
            EmitterShape::Surface => "Surface",
            EmitterShape::Impacts => "Body Impacts",
            EmitterShape::Hits => "Particle Hits",
            EmitterShape::Deaths => "Particle Deaths",
            EmitterShape::Breaks => "Bond Breaks",
            EmitterShape::Elements => "Element Values",
            EmitterShape::Crests => "Water Crests",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL
            .into_iter()
            .find(|t| t.word().eq_ignore_ascii_case(word) || t.label().eq_ignore_ascii_case(word))
    }
    /// Emits on events rather than over time.
    pub fn is_event(self) -> bool {
        matches!(
            self,
            EmitterShape::Impacts
                | EmitterShape::Hits
                | EmitterShape::Deaths
                | EmitterShape::Breaks
                | EmitterShape::Elements
        )
    }
}

/// A Particle Emitter's settings (`PhysicsData::Emitter` on a
/// `ParticleEmitter` locator). SI units; angles in degrees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ParticleEmitter {
    /// The Particles item it feeds; `None` is the scene's first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<u64>,
    pub enabled: bool,
    pub shape: EmitterShape,
    /// The shape's size in the emitter's space: radius in X, box half
    /// sizes in X, Y, Z. The item's scale stretches it.
    pub extent: [f64; 3],
    /// The mesh item a Surface emitter emits from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface: Option<u64>,
    /// The Particles item whose hits or deaths a Hits or Deaths emitter
    /// follows, or the item whose elements an Element Values emitter
    /// emits from; `None` is its own system.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events_from: Option<u64>,
    /// Element Values: the value that says how much each element emits
    /// (native version 192).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_value: Option<String>,
    /// Element Values: new particles take their element's values (native
    /// version 192 when off).
    #[serde(skip_serializing_if = "is_true")]
    pub inherit_values: bool,
    /// Body Impacts: the weakest impact that emits, N·s.
    pub min_impulse: f64,
    /// Water Crests: the foam (0 to under 1) above which the sea emits.
    #[serde(skip_serializing_if = "is_crest_foam")]
    pub crest_foam: f64,
    /// Particles per second (per event for event shapes).
    pub rate: f64,
    /// Particles at once on the first frame it emits.
    pub burst: u32,
    /// The frames it emits into; `None` follows the solver's range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<i64>,
    /// m/s along the emitter's Y (or the surface normal), and how much of
    /// it (0 to 1) varies at random.
    pub speed: f64,
    pub speed_random: f64,
    /// The cone around that direction, degrees (180: every way).
    pub spread: f64,
    /// How much of the emitter's own motion (0 to 1) particles keep.
    pub inherit: f64,
    /// Seconds a particle lives (0: until the end), and how much of it
    /// (0 to 1) varies.
    pub lifetime: f64,
    pub lifetime_random: f64,
    /// A particle's size (1: the system's radius), and how much varies.
    pub size: f64,
    pub size_random: f64,
    /// The most a particle spins at birth, rad/s about a random axis.
    pub spin: f64,
    /// Start every particle at a random rotation (else the emitter's).
    pub random_rotation: bool,
    /// Simulation values every particle starts with (physics_values.rs,
    /// native version 162).
    #[serde(skip_serializing_if = "GivenValues::is_empty")]
    pub values: GivenValues,
}

impl Default for ParticleEmitter {
    fn default() -> Self {
        Self {
            system: None,
            enabled: true,
            shape: EmitterShape::Point,
            extent: [0.5, 0.5, 0.5],
            surface: None,
            events_from: None,
            by_value: None,
            inherit_values: true,
            min_impulse: 1.0,
            crest_foam: CREST_FOAM,
            rate: 50.0,
            burst: 0,
            start: None,
            end: None,
            speed: 2.0,
            speed_random: 0.2,
            spread: 15.0,
            inherit: 0.0,
            lifetime: 3.0,
            lifetime_random: 0.2,
            size: 1.0,
            size_random: 0.0,
            spin: 0.0,
            random_rotation: true,
            values: GivenValues::new(),
        }
    }
}

impl ParticleEmitter {
    /// A new emitter of `shape`; event shapes emit a few particles per
    /// event instead of fifty a second.
    pub fn new(shape: EmitterShape) -> Self {
        let mut e = ParticleEmitter {
            shape,
            ..ParticleEmitter::default()
        };
        if shape.is_event() {
            e.rate = 5.0;
            e.spread = 60.0;
            e.lifetime = 1.0;
        }
        if shape == EmitterShape::Crests {
            // A sea-sized square; spray flies up off the crests with
            // the water's own motion.
            e.extent = [20.0, 0.0, 20.0];
            e.rate = 2000.0;
            e.speed = 3.0;
            e.spread = 30.0;
            e.inherit = 1.0;
            e.lifetime = 2.0;
        }
        if shape == EmitterShape::Breaks {
            // Crumbs fly off with the piece that breaks away.
            e.inherit = 1.0;
            e.spread = 180.0;
            e.lifetime = 0.0;
        }
        e
    }
}

/// One change to a Particles item.
#[derive(Clone, Debug, PartialEq)]
pub enum SystemEdit {
    Solver(Option<u64>),
    Enabled(bool),
    Radius(f64),
    Mass(f64),
    Drag(f64),
    DragBySize(bool),
    GravityScale(f64),
    Collide(bool),
    Bounce(f64),
    Friction(f64),
    Roll(bool),
    DieOnHit(bool),
    KeepApart(bool),
    PushBodies(bool),
    DisplaySize(f64),
    Color(crate::physics_point_values::ColorEdit),
    MaxParticles(u32),
    Prototypes(u32),
    Seed(u32),
}

fn between(name: &str, v: f64, lo: f64, hi: f64) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be between {lo} and {hi}"))
    }
}

impl SystemEdit {
    pub fn label(&self) -> &'static str {
        match self {
            SystemEdit::Solver(_) => "Particles Solver",
            SystemEdit::Enabled(_) => "Particles Enabled",
            SystemEdit::Radius(_) => "Particle Radius",
            SystemEdit::Mass(_) => "Particle Mass",
            SystemEdit::Drag(_) => "Particle Drag",
            SystemEdit::GravityScale(_) => "Gravity Scale",
            SystemEdit::Collide(_) => "Particle Collisions",
            SystemEdit::Bounce(_) => "Particle Bounce",
            SystemEdit::Friction(_) => "Particle Friction",
            SystemEdit::Roll(_) => "Particle Roll",
            SystemEdit::DragBySize(_) => "Particle Drag by Size",
            SystemEdit::DieOnHit(_) => "Die on Hit",
            SystemEdit::KeepApart(_) => "Keep Apart",
            SystemEdit::PushBodies(_) => "Particle Push Bodies",
            SystemEdit::DisplaySize(_) => "Particle Display Size",
            SystemEdit::Color(c) => c.label(),
            SystemEdit::MaxParticles(_) => "Max Particles",
            SystemEdit::Prototypes(_) => "Prototypes",
            SystemEdit::Seed(_) => "Particle Seed",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        match self {
            SystemEdit::Radius(v) => between("Radius", *v, 1.0e-5, SIZE_LIMIT),
            SystemEdit::Mass(v) => between("Mass", *v, 1.0e-9, 1.0e9),
            SystemEdit::Drag(v) => between("Drag", *v, 0.0, 1.0e4),
            SystemEdit::GravityScale(v) => between("Gravity Scale", *v, -1.0e3, 1.0e3),
            SystemEdit::Bounce(v) => between("Bounce", *v, 0.0, 1.0),
            SystemEdit::Friction(v) => between("Friction", *v, 0.0, 1.0e3),
            SystemEdit::DisplaySize(v) => {
                let (lo, hi) = DISPLAY_SIZE_RANGE;
                between("Display Size", *v, lo, hi)
            }
            SystemEdit::Color(c) => c.check(),
            SystemEdit::MaxParticles(v) if !(1..=MAX_ALIVE).contains(v) => {
                Err(format!("Max Particles must be between 1 and {MAX_ALIVE}"))
            }
            SystemEdit::Prototypes(v) if !(1..=MAX_PROTOTYPES).contains(v) => {
                Err(format!("Prototypes must be between 1 and {MAX_PROTOTYPES}"))
            }
            _ => Ok(()),
        }
    }

    pub fn apply(&self, s: &mut ParticleSystem) {
        match self {
            SystemEdit::Solver(v) => s.solver = *v,
            SystemEdit::Enabled(v) => s.enabled = *v,
            SystemEdit::Radius(v) => s.radius = *v,
            SystemEdit::Mass(v) => s.mass = *v,
            SystemEdit::Drag(v) => s.drag = *v,
            SystemEdit::GravityScale(v) => s.gravity_scale = *v,
            SystemEdit::Collide(v) => s.collide = *v,
            SystemEdit::Bounce(v) => s.bounce = *v,
            SystemEdit::Friction(v) => s.friction = *v,
            SystemEdit::Roll(v) => s.roll = *v,
            SystemEdit::DragBySize(v) => s.drag_by_size = *v,
            SystemEdit::DieOnHit(v) => s.die_on_hit = *v,
            SystemEdit::KeepApart(v) => s.keep_apart = *v,
            SystemEdit::PushBodies(v) => s.push_bodies = *v,
            SystemEdit::DisplaySize(v) => s.display_size = *v,
            SystemEdit::Color(c) => c.apply(&mut s.color_by),
            SystemEdit::MaxParticles(v) => s.max_particles = *v,
            SystemEdit::Prototypes(v) => s.prototypes = *v,
            SystemEdit::Seed(v) => s.seed = *v,
        }
    }
}

/// One change to a Particle Emitter.
#[derive(Clone, Debug, PartialEq)]
pub enum EmitterEdit {
    System(Option<u64>),
    Enabled(bool),
    Shape(EmitterShape),
    Extent([f64; 3]),
    Surface(Option<u64>),
    EventsFrom(Option<u64>),
    ByValue(Option<String>),
    InheritValues(bool),
    MinImpulse(f64),
    CrestFoam(f64),
    Rate(f64),
    Burst(u32),
    Start(Option<i64>),
    End(Option<i64>),
    Speed(f64),
    SpeedRandom(f64),
    Spread(f64),
    Inherit(f64),
    Lifetime(f64),
    LifetimeRandom(f64),
    Size(f64),
    SizeRandom(f64),
    Spin(f64),
    RandomRotation(bool),
    /// A simulation value, or `None` to take it away.
    Value(String, Option<f64>),
}

impl EmitterEdit {
    pub fn label(&self) -> &'static str {
        match self {
            EmitterEdit::System(_) => "Emitter System",
            EmitterEdit::Enabled(_) => "Emitter Enabled",
            EmitterEdit::Shape(_) => "Emitter Shape",
            EmitterEdit::Extent(_) => "Emitter Size",
            EmitterEdit::Surface(_) => "Emitter Surface",
            EmitterEdit::EventsFrom(_) => "Event System",
            EmitterEdit::ByValue(_) => "Emit by Value",
            EmitterEdit::InheritValues(_) => "Inherit Values",
            EmitterEdit::MinImpulse(_) => "Min Impulse",
            EmitterEdit::CrestFoam(_) => "Crest Foam",
            EmitterEdit::Rate(_) => "Emission Rate",
            EmitterEdit::Burst(_) => "Burst",
            EmitterEdit::Start(_) => "Emitter Start",
            EmitterEdit::End(_) => "Emitter End",
            EmitterEdit::Speed(_) => "Emission Speed",
            EmitterEdit::SpeedRandom(_) => "Speed Random",
            EmitterEdit::Spread(_) => "Spread",
            EmitterEdit::Inherit(_) => "Inherit Motion",
            EmitterEdit::Lifetime(_) => "Lifetime",
            EmitterEdit::LifetimeRandom(_) => "Lifetime Random",
            EmitterEdit::Size(_) => "Particle Size",
            EmitterEdit::SizeRandom(_) => "Size Random",
            EmitterEdit::Spin(_) => "Particle Spin",
            EmitterEdit::RandomRotation(_) => "Random Rotation",
            EmitterEdit::Value(..) => "Emitter Value",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        match self {
            EmitterEdit::Extent(v) => v
                .iter()
                .try_for_each(|s| between("A size", *s, 0.0, SIZE_LIMIT)),
            EmitterEdit::MinImpulse(v) => between("Min Impulse", *v, 0.0, 1.0e9),
            EmitterEdit::CrestFoam(v) => between("Crest Foam", *v, 0.0, MAX_CREST_FOAM),
            EmitterEdit::Rate(v) => between("Rate", *v, 0.0, RATE_LIMIT),
            EmitterEdit::Burst(v) if *v > MAX_ALIVE => {
                Err(format!("Burst must be between 0 and {MAX_ALIVE}"))
            }
            EmitterEdit::Speed(v) => between("Speed", *v, -SPEED_LIMIT, SPEED_LIMIT),
            EmitterEdit::SpeedRandom(v) => between("Speed Random", *v, 0.0, 1.0),
            EmitterEdit::Spread(v) => between("Spread", *v, 0.0, 180.0),
            EmitterEdit::Inherit(v) => between("Inherit Motion", *v, 0.0, 1.0),
            EmitterEdit::Lifetime(v) => between("Lifetime", *v, 0.0, LIFETIME_LIMIT),
            EmitterEdit::LifetimeRandom(v) => between("Lifetime Random", *v, 0.0, 1.0),
            EmitterEdit::Size(v) => between("Size", *v, 1.0e-4, 1.0e4),
            EmitterEdit::SizeRandom(v) => between("Size Random", *v, 0.0, 1.0),
            EmitterEdit::Spin(v) => between("Spin", *v, 0.0, 1.0e4),
            EmitterEdit::Value(name, v) => crate::physics_values::check(name, *v),
            EmitterEdit::ByValue(Some(name)) => crate::physics_values::check(name, None),
            _ => Ok(()),
        }
    }

    pub fn apply(&self, e: &mut ParticleEmitter) {
        match self {
            EmitterEdit::System(v) => e.system = *v,
            EmitterEdit::Enabled(v) => e.enabled = *v,
            EmitterEdit::Shape(v) => e.shape = *v,
            EmitterEdit::Extent(v) => e.extent = *v,
            EmitterEdit::Surface(v) => e.surface = *v,
            EmitterEdit::EventsFrom(v) => e.events_from = *v,
            EmitterEdit::ByValue(v) => e.by_value = v.clone(),
            EmitterEdit::InheritValues(v) => e.inherit_values = *v,
            EmitterEdit::MinImpulse(v) => e.min_impulse = *v,
            EmitterEdit::CrestFoam(v) => e.crest_foam = *v,
            EmitterEdit::Rate(v) => e.rate = *v,
            EmitterEdit::Burst(v) => e.burst = *v,
            EmitterEdit::Start(v) => e.start = *v,
            EmitterEdit::End(v) => e.end = *v,
            EmitterEdit::Speed(v) => e.speed = *v,
            EmitterEdit::SpeedRandom(v) => e.speed_random = *v,
            EmitterEdit::Spread(v) => e.spread = *v,
            EmitterEdit::Inherit(v) => e.inherit = *v,
            EmitterEdit::Lifetime(v) => e.lifetime = *v,
            EmitterEdit::LifetimeRandom(v) => e.lifetime_random = *v,
            EmitterEdit::Size(v) => e.size = *v,
            EmitterEdit::SizeRandom(v) => e.size_random = *v,
            EmitterEdit::Spin(v) => e.spin = *v,
            EmitterEdit::RandomRotation(v) => e.random_rotation = *v,
            EmitterEdit::Value(name, v) => crate::physics_values::set(&mut e.values, name, *v),
        }
    }
}

impl Item {
    /// A Particles item: a mesh item with a particle system block.
    pub fn is_particles(&self) -> bool {
        self.particles().is_some()
    }
    /// Its settings, when it is a Particles item.
    pub fn particles(&self) -> Option<&ParticleSystem> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::Particles(s)) => Some(s),
            _ => None,
        }
    }
    /// A Particles item's settings to change.
    pub fn particles_mut(&mut self) -> Option<&mut ParticleSystem> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::Particles(s)) => Some(s),
            _ => None,
        }
    }
    /// A Particle Emitter item.
    pub fn is_particle_emitter(&self) -> bool {
        self.locator == Some(LocatorKind::ParticleEmitter)
    }
    /// Its settings, when it is a Particle Emitter.
    pub fn particle_emitter(&self) -> Option<&ParticleEmitter> {
        if !self.is_particle_emitter() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::Emitter(e)) => Some(e),
            _ => None,
        }
    }
    /// A Particle Emitter's settings to change.
    pub fn particle_emitter_mut(&mut self) -> Option<&mut ParticleEmitter> {
        if !self.is_particle_emitter() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::Emitter(e)) => Some(e),
            _ => None,
        }
    }
}

impl Scene {
    /// The Particles items, in item order.
    pub fn particle_systems(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.is_particles())
    }
    /// The Particle Emitter items, in item order.
    pub fn particle_emitters(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.particle_emitter().is_some())
    }
    /// The solver a Particles item belongs to: its own pick when that is
    /// still a solver, else the scene's first one.
    pub fn solver_of_particles(&self, item: &Item) -> Option<u64> {
        let s = item.particles()?;
        if let Some(id) = s.solver
            && self.item(id).is_some_and(|s| s.dynamics_solver().is_some())
        {
            return Some(id);
        }
        self.dynamics_solvers().next().map(|s| s.id)
    }
    /// The Particles item an emitter feeds: its own pick when that is
    /// still one, else the scene's first one.
    pub fn system_of_emitter(&self, item: &Item) -> Option<u64> {
        let e = item.particle_emitter()?;
        if let Some(id) = e.system
            && self.item(id).is_some_and(Item::is_particles)
        {
            return Some(id);
        }
        self.particle_systems().next().map(|s| s.id)
    }

    /// Adds a Particles item (an empty mesh) at the end of the item list
    /// and selects it.
    pub fn add_particles(&mut self) -> Result<u64> {
        let name = self.free_name(PARTICLES_NAME);
        self.new_mesh_named(Some(name))?;
        let item = self.items.last_mut().expect("just added");
        item.common.physics = Some(Box::new(PhysicsData::Particles(ParticleSystem::default())));
        Ok(item.id)
    }

    /// Adds a Particle Emitter of `shape` at `transform` feeding `system`.
    /// The selection is left alone.
    pub fn add_particle_emitter(
        &mut self,
        shape: EmitterShape,
        transform: Transform,
        system: Option<u64>,
    ) -> Result<u64> {
        let id = self.add_locator_kind(LocatorKind::ParticleEmitter, EMITTER_NAME)?;
        let item = self.item_mut(id).expect("just added");
        item.transform = transform;
        let mut emitter = ParticleEmitter::new(shape);
        emitter.system = system;
        item.common.physics = Some(Box::new(PhysicsData::Emitter(emitter)));
        Ok(id)
    }
}

// ------------------------------------------------------------ shown points

/// One system's particles at the shown frame, in world space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointData {
    pub ids: Vec<u64>,
    pub positions: Vec<DVec3>,
    pub orientations: Vec<DQuat>,
    /// 1: the system's radius.
    pub sizes: Vec<f64>,
    /// Which prototype each shows; `prototypes` is how many there are.
    pub members: Vec<u32>,
    pub prototypes: u32,
    /// m/s, world space.
    pub velocities: Vec<DVec3>,
    /// Each simulation value by name, one per point, sorted by name
    /// (`physics_point_values.rs`).
    pub values: Vec<(String, Vec<f32>)>,
}

impl PointData {
    pub fn len(&self) -> usize {
        self.positions.len()
    }
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
}

/// One Particles item's shown points: the data, and its mesh in the
/// item's space for the world matrix it had then. The mesh is built only
/// when something reads it, and its Replicator maps only when a
/// Replicator reads them: a frame that only draws dots builds no
/// per-point maps (review of #862).
#[derive(Clone, Debug)]
pub struct ShownPoints {
    pub data: Arc<PointData>,
    pub world: DMat4,
    bare: OnceLock<MeshSlot>,
    mapped: OnceLock<MeshSlot>,
    bounds: OnceLock<Option<[DVec3; 2]>>,
}

impl ShownPoints {
    /// The box around the points, in world space; `None` without any.
    pub fn bounds(&self) -> Option<[DVec3; 2]> {
        *self.bounds.get_or_init(|| {
            let (first, rest) = self.data.positions.split_first()?;
            Some(
                rest.iter()
                    .fold([*first; 2], |[lo, hi], p| [lo.min(*p), hi.max(*p)]),
            )
        })
    }
    /// The points as a mesh, with the Replicator's maps when `maps`.
    pub fn mesh(&self, maps: bool) -> &MeshSlot {
        if maps {
            (self.mapped).get_or_init(|| points_mesh(&self.data, self.world).into())
        } else {
            (self.bare).get_or_init(|| bare_points(&self.data, self.world).into())
        }
    }
}

/// The simulated particles at the current time, by Particles item
/// (`Scene::particle_points`). Shared by scene copies, never saved, and
/// equal to any other: like `PhysicsPoses`, a view of the cache.
///
/// At and before a solver's start frame its items show their own mesh,
/// so they have no shown points; their start-frame particles are kept
/// apart (`held`) for whoever wraps them, such as a Particle Surface,
/// which is then already full on the first frame (#2517).
#[derive(Clone, Default)]
pub struct ParticlePoints(
    Arc<BTreeMap<u64, ShownPoints>>,
    Arc<BTreeMap<u64, ShownPoints>>,
);

/// Each system's points as shown points.
fn shown_map(points: BTreeMap<u64, (Arc<PointData>, DMat4)>) -> BTreeMap<u64, ShownPoints> {
    points
        .into_iter()
        .map(|(id, (data, world))| {
            let shown = ShownPoints {
                data,
                world,
                bare: OnceLock::new(),
                mapped: OnceLock::new(),
                bounds: OnceLock::new(),
            };
            (id, shown)
        })
        .collect()
}

impl ParticlePoints {
    /// The points of each system, with each item's world matrix now.
    pub fn new(points: BTreeMap<u64, (Arc<PointData>, DMat4)>) -> Self {
        Self(Arc::new(shown_map(points)), Arc::default())
    }
    /// The same, with `held`: the start-frame particles of the systems
    /// whose solver hasn't started at the current time.
    pub fn with_held(self, held: BTreeMap<u64, (Arc<PointData>, DMat4)>) -> Self {
        Self(self.0, Arc::new(shown_map(held)))
    }
    /// Cache identity, as `PhysicsPoses::same_snapshot`.
    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        let shown = Arc::ptr_eq(&self.0, &other.0) || (self.0.is_empty() && other.0.is_empty());
        let held = Arc::ptr_eq(&self.1, &other.1) || (self.1.is_empty() && other.1.is_empty());
        shown && held
    }
    /// System `id`'s start-frame particles while its solver hasn't
    /// started (the item itself shows its mesh then).
    pub fn held(&self, id: u64) -> Option<&ShownPoints> {
        self.1.get(&id)
    }
    /// The same map of held particles, for points moved for motion blur
    /// (a solver that hasn't started moves nothing).
    pub(crate) fn held_from(self, other: &Self) -> Self {
        Self(self.0, Arc::clone(&other.1))
    }
    pub fn get(&self, id: u64) -> Option<&ShownPoints> {
        self.0.get(&id)
    }
    /// No shown points and none held.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty() && self.1.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u64, &ShownPoints)> + '_ {
        self.0.iter().map(|(&id, p)| (id, p))
    }
}

impl PartialEq for ParticlePoints {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for ParticlePoints {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ParticlePoints({} systems)", self.0.len())
    }
}

pub(crate) fn vector_map(values: impl Iterator<Item = (u32, Vec<f64>)>) -> TypedMap {
    TypedMap {
        kind: "vector3".into(),
        dimension: 3,
        zero_default: false,
        points: values.collect(),
        corners: Vec::new(),
    }
}

fn weight_map(values: impl Iterator<Item = (u32, Vec<f64>)>) -> TypedMap {
    TypedMap {
        kind: "weight1".into(),
        dimension: 1,
        zero_default: false,
        points: values.collect(),
        corners: Vec::new(),
    }
}

/// A points-only mesh of `data` in the space of an item at `world`, with
/// the Replicator's maps: rotation (XYZ angles), scale (when a size isn't
/// 1), id, and member (with more than one prototype).
pub fn points_mesh(data: &PointData, world: DMat4) -> Mesh {
    let mut mesh = bare_points(data, world);
    let (_, item_turn, _) = world.to_scale_rotation_translation();
    let unturn = if item_turn.is_finite() && item_turn.length() > 0.5 {
        item_turn.normalize().inverse()
    } else {
        DQuat::IDENTITY
    };
    let order = Transform::default();
    let n = data.len() as u32;
    let maps = &mut mesh.attributes.typed_maps;
    maps.insert(
        ROTATION_MAP.into(),
        vector_map((0..n).map(|v| {
            let q = data
                .orientations
                .get(v as usize)
                .copied()
                .unwrap_or(DQuat::IDENTITY);
            (v, order.angles_for(unturn * q).to_array().to_vec())
        })),
    );
    if data.sizes.iter().any(|&s| s != 1.0) {
        maps.insert(
            SCALE_MAP.into(),
            vector_map(
                data.sizes
                    .iter()
                    .enumerate()
                    .map(|(v, &s)| (v as u32, vec![s; 3])),
            ),
        );
    }
    maps.insert(
        ID_MAP.into(),
        weight_map(
            data.ids
                .iter()
                .enumerate()
                .map(|(v, &id)| (v as u32, vec![id as f64])),
        ),
    );
    maps.extend(crate::physics_point_values::value_maps(data));
    if data.prototypes > 1 {
        maps.insert(
            MEMBER_MAP.into(),
            weight_map(
                data.members
                    .iter()
                    .enumerate()
                    .map(|(v, &m)| (v as u32, vec![f64::from(m)])),
            ),
        );
    }
    mesh
}

/// `data`'s points alone, in the space of an item at `world`.
fn bare_points(data: &PointData, world: DMat4) -> Mesh {
    let inverse = world.inverse();
    Mesh {
        vertices: (data.positions.iter())
            .map(|p| inverse.transform_point3(*p))
            .collect(),
        ..Default::default()
    }
}

/// The scene with every Particles item showing its simulated points;
/// `None` when nothing is simulated (`meshops/evaluate.rs`).
pub fn with_particles(scene: &Scene) -> Option<Scene> {
    if scene.particle_points.is_empty() {
        return None;
    }
    let mut out = scene.clone();
    let mut changed = false;
    // Only a Replicator reads the per-point maps.
    let replicated: BTreeSet<u64> = (scene.items.iter())
        .filter_map(|i| Some(i.replicator.as_deref()?.point_source))
        .collect();
    for (id, shown) in scene.particle_points.iter() {
        let Some(n) = out.items.iter().position(|i| i.id == id) else {
            continue;
        };
        if !out.items[n].shows_simulated_points() {
            continue;
        }
        let Ok(world) = scene.world_matrix(id) else {
            continue;
        };
        // Moved since the points were shown (a drag): built again here.
        // Points with simulation values show them as maps too.
        let maps = replicated.contains(&id) || !shown.data.values.is_empty();
        out.items[n].mesh = match (world == shown.world, maps) {
            (true, _) => shown.mesh(maps).clone(),
            (false, true) => points_mesh(&shown.data, world).into(),
            (false, false) => bare_points(&shown.data, world).into(),
        };
        changed = true;
    }
    changed.then_some(out)
}

/// Whether a Particle Emitter emits from water crests or has a Crest Foam
/// of its own (`scene-features/water_crests.feature`).
/// Whether a Particles item of `scene` has Drag by Size on.
pub(crate) fn has_drag_by_size(scene: &Scene) -> bool {
    (scene.items.iter()).any(|item| item.particles().is_some_and(|s| s.drag_by_size))
}

pub(crate) fn has_water_crests(scene: &Scene) -> bool {
    (scene.items.iter()).any(|item| {
        item.particle_emitter()
            .is_some_and(|e| e.shape == EmitterShape::Crests || e.crest_foam != CREST_FOAM)
    })
}
