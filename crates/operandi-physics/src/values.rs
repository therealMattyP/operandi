//! Simulation values: named numbers on every element a solver steps
//! (particles, material points, ...). Solvers read a short list of fixed
//! names ([`STICK`], [`SLEEP`], [`REMOVE`], and on cloth points
//! [`INFLATE`], [`STIFFNESS`], [`PIN`], [`GOAL`] with their targets,
//! [`BREAK_STRETCH`], on rigid bodies [`ACTIVE`] and [`GOAL`]), and
//! write [`STUCK`], [`TORN`], [`SWOLLEN`] and the [`HIT`]
//! names; any
//! other name is the user's own and travels with its element untouched.
//! An element without a channel has the name's default ([`default_of`]).
//!
//! The names are Operandi's own and *provisional* (PHYS-Q29, PHYS-Q37,
//! PHYS-Q38, PHYS-Q39, PHYS-Q40).

use serde::{Deserialize, Serialize};

/// 0 to 1: how much an element holds on to what it touches. At 1 (or
/// more) a particle stays where it hit a body and rides it; below, the
/// sliding and bouncing are cut by that share.
pub const STICK: &str = "stick";
/// Above 0.5 an element isn't moved: it keeps its place, and its speed is
/// zero. Others still meet it.
pub const SLEEP: &str = "sleep";
/// Above 0.5 an element is taken out at the end of the step it was set in.
pub const REMOVE: &str = "remove";

/// Cloth: pressure in pascals pushing the point along the cloth's normal
/// there (its share of the triangles around it); below 0 it sucks in.
pub const INFLATE: &str = "inflate";
/// Cloth: how stiff the springs on the point are, times the cloth's own
/// stiffness (a spring takes the mean of its two points). 1 by default;
/// 0 leaves the spring out.
pub const STIFFNESS: &str = "stiffness";
/// Cloth: the springs on the point are this many times their rest
/// length (a spring takes the mean of its two points). 1 by default;
/// below 1 the cloth pulls in like stretched rubber or shrink film,
/// above 1 it grows.
pub const REST_SCALE: &str = "restScale";
/// Cloth: above 0.5 the point is held. It moves to `pinX/Y/Z` over the
/// frame on every axis that has one and keeps its place on the others;
/// the cloth around it hangs from it.
pub const PIN: &str = "pin";
pub const PIN_AT: [&str; 3] = ["pinX", "pinY", "pinZ"];
/// Cloth and rigid bodies: 0 to 1, the share of the way to `goalX/Y/Z`
/// (each axis without one: the start place) the point or body is pulled
/// each frame (for cloth spread over the substeps).
pub const GOAL: &str = "goal";
pub const GOAL_AT: [&str; 3] = ["goalX", "goalY", "goalZ"];

/// Rigid bodies (body_rules.rs): below 0.5 the body is held where it is
/// (others still meet it); 1 by default.
pub const ACTIVE: &str = "active";

/// Cloth: above 0, how far a spring on the point may stretch past its
/// rest length (0.5: half as long again) before it tears; a spring takes
/// the smaller of its two points' (where both have one). The triangles on
/// a torn spring leave the cloth. 0 or less never tears.
pub const BREAK_STRETCH: &str = "breakStretch";
/// Read by material bodies of sand and soil: extra cohesion in pascals
/// on top of the material's own, so a wet patch holds together
/// (PHYS-Q44). Read by particles: pascals over the particle's
/// cross-section that pull it onto the bodies and (with Keep Apart) the
/// particles within reach and hold it against sliding
/// (`particle_cohesion.rs`, PHYS-Q72).
pub const COHESION: &str = "cohesion";
/// Read by material bodies that melt (`mpm_melt.rs`): the point's
/// temperature in kelvin above the ambient air; the solver also writes it
/// as the point takes up heat from smoke and fire and shares it
/// (PHYS-Q63).
pub const TEMPERATURE: &str = "temperature";
/// Material points (`mpm_water.rs`): 0 to 1, how wet the point is. It
/// gets wetter while it touches a liquid (both with Push Bodies on) and
/// stays so; a wet point of sand or soil loses that share of its
/// cohesion, so water washes a damp heap down. Written while the body
/// meets a liquid; set from outside, it is how wet the point starts.
pub const WET: &str = "wet";
/// Read by material bodies that keep a shape (elastic, snow, sand, soil;
/// mpm_swell.rs): how many times its size as made the point wants to be,
/// 1 by default, held to `SWELL_RANGE`; its mass stays. An elastic body
/// grows or shrinks to it like rising dough or popping corn. Grains only
/// push: swollen sand, soil and snow push apart and keep going, and
/// below 1 they don't pull together. Liquids leave it aside (PHYS-Q64).
pub const SWELL: &str = "swell";
/// Read by liquids (flip_density.rs): the particle's density, kg/m³; 0
/// or less (the default) is the liquid's own Density. Lighter liquid
/// rises through heavier liquid of the same domain (PHYS-Q66).
pub const DENSITY: &str = "density";
/// Read by liquids (flip_density.rs): the particle's dynamic viscosity,
/// Pa·s; 0 or less (the default) is the liquid's own Viscosity, so honey
/// can stay thick inside water (PHYS-Q66).
pub const VISCOSITY: &str = "viscosity";
/// The sizes `swell` is held to.
pub const SWELL_RANGE: (f32, f32) = (0.2, 5.0);
/// Read by particles: the particle's radius in metres; above 0 it sets
/// the particle's scale (size, mass and collisions) before each frame
/// (PHYS-Q44).
pub const RADIUS: &str = "radius";

/// How many times a particle's line was born from an element: an
/// emitter that emits from elements (element_emit.rs) gives each new
/// particle its element's generation plus one (PHYS-Q49).
pub const GENERATION: &str = "generation";

/// Names the solvers write; set from outside they are overwritten.
/// `stuck`: 1 + the index of the collider a stuck particle rides, 0 when
/// free. `stuckX`, `stuckY`, `stuckZ`: where on that collider, in its own
/// frame.
pub const STUCK: &str = "stuck";
pub const STUCK_AT: [&str; 3] = ["stuckX", "stuckY", "stuckZ"];
/// Particles (particle_cohesion.rs): how hard the particle was pulled
/// against its `cohesion` in the frame, as a share of what it holds
/// (the most of any pair or body); above 1 it slipped. A rule can set
/// `cohesion` to 0 when it is high, so the particle breaks off for good.
/// Only while a particle of its item has cohesion.
pub const COHESION_LOAD: &str = "cohesionLoad";
/// Cloth: 1 on a point once a spring on it has torn, else 0.
pub const TORN: &str = "torn";
/// Cloth (cloth_hold.rs): 1 on the points of a closed cloth that holds
/// liquid; they keep out of the liquid even once the cloth tears, until
/// they are out of it and go back to 0.
pub const HOLDING: &str = "holding";
/// Material points: the size a point had swollen to at the end of the
/// frame (mpm_swell.rs), which a new `swell` is eased in from.
pub const SWOLLEN: &str = "swollen";
/// Cloth: the push (N·s, per axis) other cloths gave the point in the
/// frame before, which it takes in the next (`cloth_cloth.rs`); only
/// while one did.
pub const PUSHED_AT: [&str; 3] = ["pushedX", "pushedY", "pushedZ"];
/// Cloth: how much of other cloths leant on the point with that push,
/// kg (`cloth_cloth.rs`); only while one did.
pub const PUSHED_MASS: &str = "pushedMass";
/// Particles, material points, cloth points (hits.rs): 1 while the
/// element touches a body at the end of a frame, else 0; where on the
/// body (`hitX/Y/Z`), the way out of it there (`hitNX/NY/NZ`) and how fast
/// it moves against the body's surface (`hitSpeed`). Written only for
/// targets whose rules read one of them.
pub const HIT: &str = "hit";
pub const HIT_SPEED: &str = "hitSpeed";
pub const HIT_AT: [&str; 3] = ["hitX", "hitY", "hitZ"];
pub const HIT_NORMAL: [&str; 3] = ["hitNX", "hitNY", "hitNZ"];

/// Whether `name` is one hits.rs writes.
pub fn is_hit(name: &str) -> bool {
    name == HIT || name == HIT_SPEED || HIT_AT.contains(&name) || HIT_NORMAL.contains(&name)
}

/// The value an element without the channel has.
pub fn default_of(name: &str) -> f32 {
    match name {
        STIFFNESS | ACTIVE | REST_SCALE | SWELL | SWOLLEN => 1.0,
        _ => 0.0,
    }
}

/// One named number per element, in element order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub name: String,
    pub data: Vec<f32>,
}

/// The values of one list of elements (a particle system, a material
/// body, ...): channels in the order they were made, each as long as the
/// list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Values {
    pub channels: Vec<Channel>,
}

impl Values {
    pub fn is_empty(&self) -> bool {
        self.channels.is_empty()
    }

    /// The channel `name`, if any element has it.
    pub fn get(&self, name: &str) -> Option<&[f32]> {
        (self.channels.iter())
            .find(|c| c.name == name)
            .map(|c| c.data.as_slice())
    }

    /// Element `i`'s value of `name`, or the default.
    pub fn value(&self, name: &str, i: usize) -> f32 {
        self.get(name)
            .and_then(|d| d.get(i).copied())
            .unwrap_or_else(|| default_of(name))
    }

    /// The channel `name` for `len` elements, made with the default when
    /// it isn't there yet.
    pub fn channel_mut(&mut self, name: &str, len: usize) -> &mut Vec<f32> {
        let at = match self.channels.iter().position(|c| c.name == name) {
            Some(at) => at,
            None => {
                self.channels.push(Channel {
                    name: name.to_string(),
                    data: vec![default_of(name); len],
                });
                self.channels.len() - 1
            }
        };
        &mut self.channels[at].data
    }

    /// Sets element `i`'s `name` (of `len` elements).
    pub fn set(&mut self, name: &str, i: usize, len: usize, v: f32) {
        self.channel_mut(name, len)[i] = v;
    }

    /// Adds one element at the end with these values; channels it doesn't
    /// name get their default, names no element had yet get a channel.
    /// `len` is how many elements there were before.
    pub fn push(&mut self, len: usize, given: &[(String, f32)]) {
        for (name, _) in given {
            self.channel_mut(name, len);
        }
        for c in &mut self.channels {
            let v = (given.iter())
                .find(|(name, _)| *name == c.name)
                .map_or_else(|| default_of(&c.name), |g| g.1);
            c.data.push(v);
        }
    }

    /// Keeps the elements `keep` says yes to, in order.
    pub fn retain(&mut self, keep: &[bool]) {
        for c in &mut self.channels {
            let mut i = 0;
            c.data.retain(|_| {
                i += 1;
                keep[i - 1]
            });
        }
    }

    /// Whether every channel has `len` entries and a name of its own.
    pub fn is_consistent(&self, len: usize) -> bool {
        let lengths = self.channels.iter().all(|c| c.data.len() == len);
        let names = (self.channels.iter().enumerate())
            .all(|(n, c)| !self.channels[..n].iter().any(|d| d.name == c.name));
        lengths && names
    }
}

/// Refuses values given to every element of `what` with a bad name, a
/// name given twice or a number that isn't finite.
pub(crate) fn validate_given(given: &[(String, f32)], what: &str) -> crate::error::Result<()> {
    let bad = (given.iter().enumerate()).find(|(n, (name, v))| {
        !valid_name(name) || !v.is_finite() || given[..*n].iter().any(|o| o.0 == *name)
    });
    match bad {
        Some((_, (name, _))) => Err(crate::error::PhysicsError::InvalidSetup(format!(
            "{what}: value {name:?} needs a name of letters, digits and _ (given once, not stuck, stuckX/Y/Z, torn, pushedX/Y/Z or a hit name) and a finite number"
        ))),
        None => Ok(()),
    }
}

/// Whether `name` may be given to elements: not empty, not one the
/// solvers write, letters, digits and `_` only.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != STUCK
        && name != TORN
        && name != SWOLLEN
        && !is_hit(name)
        && !STUCK_AT.contains(&name)
        && !PUSHED_AT.contains(&name)
        && name != PUSHED_MASS
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
