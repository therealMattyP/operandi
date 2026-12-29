//! Whitewater (core side): a mesh item that shows the spray, foam and
//! bubbles a liquid makes where it traps air, breaks at a crest or runs
//! fast, as points at every simulated frame.
//!
//! The item's settings (`PhysicsData::Whitewater`) name the liquid: a
//! material body of type Liquid. The adapter (physics_whitewater_adapter.rs)
//! hands them to the liquid's solver, which makes the whitewater frame by
//! frame from the liquid's own frames (`operandi-physics` whitewater.rs).
//! The whitewater never acts back on the liquid, so a change here leaves
//! the liquid's frames as they are: only the whitewater is made again.
//! Where a frame is simulated, the shown scene replaces the item's mesh
//! with one point per particle (`physics_particles::with_particles`); each
//! point says which kind it is (the Replicator's member map: 0 spray,
//! 1 foam, 2 bubble), so a Replicator can show each kind as another mesh.
//!
//! Scene data only, like `physics_surface.rs`. Whitewater goes beyond the
//! handoff spec: every name, default and range here is Operandi's own and
//! *provisional* (PHYS-Q27 in docs/SPECIFICATION_QUESTIONS.md).
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::physics_items::PhysicsData;
use crate::scene::{Item, Scene};

/// A new whitewater's name, after its liquid's: "<liquid> Whitewater".
pub const WHITEWATER_SUFFIX: &str = "Whitewater";
/// Particles a voxel makes a second, the most a row takes.
pub const RATE_LIMIT: f64 = 100_000.0;
/// m/s, the most a speed row takes.
pub const SPEED_LIMIT: f64 = 1000.0;
/// The most a Crest Sharpness row takes (about 3 is a thin sheet's edge).
pub const SHARPNESS_LIMIT: f64 = 100.0;
/// Seconds, the longest foam can last.
pub const LIFETIME_LIMIT: f64 = 3600.0;
/// × gravity, either way.
pub const BUOYANCY_LIMIT: f64 = 100.0;
/// 1/s.
pub const DRAG_LIMIT: f64 = 1000.0;
/// The most particles one whitewater can be told to keep (the solver's
/// own limit, `operandi_physics::MAX_WHITEWATER_PARTICLES`).
pub const PARTICLE_LIMIT: u32 = 16_000_000;
/// How many kinds of particle there are (spray, foam, bubble): what a
/// Replicator on the item sees as its prototypes.
pub const KINDS: u32 = 3;

/// A whitewater's settings (`PhysicsData::Whitewater` on a mesh item). SI
/// units. The defaults are the solver's (`WhitewaterDesc::default`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Whitewater {
    /// The liquid it is made from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<u64>,
    /// Switched off: none is made, the item shows its own mesh.
    pub enabled: bool,
    /// Particles a voxel makes a second at a wave crest, and where the
    /// liquid traps air, each at its full strength and the full speed.
    pub wave_crest_rate: f64,
    pub trapped_air_rate: f64,
    /// How sharp a crest has to be for any whitewater, and for all of it.
    pub wave_crest_range: [f64; 2],
    /// m/s: how hard the liquid has to run into itself for any trapped
    /// air, and for all of it.
    pub trapped_air_range: [f64; 2],
    /// m/s: the liquid's speed below which it makes none, and from which
    /// it makes all.
    pub speed_range: [f64; 2],
    /// Seconds foam lasts: the shortest and the longest.
    pub foam_lifetime: [f64; 2],
    /// How hard bubbles rise, × gravity.
    pub buoyancy: f64,
    /// 1/s: how fast a bubble takes on the liquid's velocity.
    pub bubble_drag: f64,
    /// 1/s: how fast the air slows spray.
    pub spray_drag: f64,
    /// No more particles are made past this many.
    pub max_particles: u32,
    /// Another seed gives another whitewater of the same kind.
    pub seed: u32,
    /// A new particle's shown size (1: as the points and copies are), and
    /// how much less or more each gets by chance, 0 to 1. It is the
    /// particle's `scale` value, which a rule can read and change.
    #[serde(skip_serializing_if = "is_one")]
    pub size: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub size_random: f64,
    /// Which kinds the item's points show: spray, foam, bubbles. Every
    /// kind is simulated either way; a hidden one is left out of the
    /// points, so a Replicator or Particle Surface on the item doesn't see
    /// it either.
    #[serde(skip_serializing_if = "all_shown")]
    pub shown: [bool; 3],
    /// Shows the points in colours by a value (only the drawing).
    #[serde(skip_serializing_if = "crate::physics_point_values::ColorByValue::is_default")]
    pub color_by: Box<crate::physics_point_values::ColorByValue>,
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn all_shown(v: &[bool; 3]) -> bool {
    *v == [true; 3]
}

/// The most a whitewater's Size row takes.
pub const SIZE_LIMIT: f64 = 1000.0;

/// Whether a scene has a whitewater with a size of its own or a kind
/// hidden (`whitewater_look.feature`).
pub(crate) fn has_whitewater_looks(scene: &Scene) -> bool {
    (scene.items.iter().filter_map(Item::whitewater))
        .any(|w| !is_one(&w.size) || !is_zero(&w.size_random) || !all_shown(&w.shown))
}

impl Default for Whitewater {
    fn default() -> Self {
        Self {
            source: None,
            enabled: true,
            wave_crest_rate: 200.0,
            trapped_air_rate: 200.0,
            wave_crest_range: [0.5, 2.5],
            trapped_air_range: [4.0, 16.0],
            speed_range: [0.5, 3.0],
            foam_lifetime: [1.0, 4.0],
            buoyancy: 2.0,
            bubble_drag: 12.0,
            spray_drag: 0.1,
            max_particles: 2_000_000,
            seed: 0,
            size: 1.0,
            size_random: 0.0,
            shown: [true; 3],
            color_by: Default::default(),
        }
    }
}

/// One edit of a whitewater's settings.
#[derive(Clone, Debug, PartialEq)]
pub enum WhitewaterEdit {
    Source(u64),
    Enabled(bool),
    WaveCrestRate(f64),
    TrappedAirRate(f64),
    WaveCrestFrom(f64),
    WaveCrestTo(f64),
    TrappedAirFrom(f64),
    TrappedAirTo(f64),
    SpeedFrom(f64),
    SpeedTo(f64),
    FoamLifetimeFrom(f64),
    FoamLifetimeTo(f64),
    Buoyancy(f64),
    BubbleDrag(f64),
    SprayDrag(f64),
    MaxParticles(u32),
    Seed(u32),
    Size(f64),
    SizeRandom(f64),
    /// Show one kind (0 spray, 1 foam, 2 bubbles) or not.
    Show(usize, bool),
    Color(crate::physics_point_values::ColorEdit),
}

fn between(name: &str, v: f64, lo: f64, hi: f64) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be between {lo} and {hi}"))
    }
}

/// Sets the lower end of a range; the upper end goes up with it.
fn set_from(range: &mut [f64; 2], v: f64) {
    *range = [v, range[1].max(v)];
}

/// Sets the upper end of a range; the lower end comes down with it.
fn set_to(range: &mut [f64; 2], v: f64) {
    *range = [range[0].min(v), v];
}

impl WhitewaterEdit {
    /// The row's label, which is also the undo step's name.
    pub fn label(&self) -> &'static str {
        match self {
            WhitewaterEdit::Source(_) => "Whitewater Liquid",
            WhitewaterEdit::Enabled(_) => "Enable Whitewater",
            WhitewaterEdit::WaveCrestRate(_) => "Wave Crest Rate",
            WhitewaterEdit::TrappedAirRate(_) => "Trapped Air Rate",
            WhitewaterEdit::WaveCrestFrom(_) => "Crest Sharpness From",
            WhitewaterEdit::WaveCrestTo(_) => "Crest Sharpness To",
            WhitewaterEdit::TrappedAirFrom(_) => "Trapped Air From",
            WhitewaterEdit::TrappedAirTo(_) => "Trapped Air To",
            WhitewaterEdit::SpeedFrom(_) => "Speed From",
            WhitewaterEdit::SpeedTo(_) => "Speed To",
            WhitewaterEdit::FoamLifetimeFrom(_) => "Foam Lifetime From",
            WhitewaterEdit::FoamLifetimeTo(_) => "Foam Lifetime To",
            WhitewaterEdit::Buoyancy(_) => "Buoyancy",
            WhitewaterEdit::BubbleDrag(_) => "Bubble Drag",
            WhitewaterEdit::SprayDrag(_) => "Spray Drag",
            WhitewaterEdit::MaxParticles(_) => "Most Particles",
            WhitewaterEdit::Seed(_) => "Seed",
            WhitewaterEdit::Size(_) => "Size",
            WhitewaterEdit::SizeRandom(_) => "Size Random",
            WhitewaterEdit::Show(0, _) => "Show Spray",
            WhitewaterEdit::Show(1, _) => "Show Foam",
            WhitewaterEdit::Show(_, _) => "Show Bubbles",
            WhitewaterEdit::Color(c) => c.label(),
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        let name = self.label();
        match self {
            WhitewaterEdit::WaveCrestRate(v) | WhitewaterEdit::TrappedAirRate(v) => {
                between(name, *v, 0.0, RATE_LIMIT)
            }
            WhitewaterEdit::WaveCrestFrom(v) | WhitewaterEdit::WaveCrestTo(v) => {
                between(name, *v, 0.0, SHARPNESS_LIMIT)
            }
            WhitewaterEdit::TrappedAirFrom(v)
            | WhitewaterEdit::TrappedAirTo(v)
            | WhitewaterEdit::SpeedFrom(v)
            | WhitewaterEdit::SpeedTo(v) => between(name, *v, 0.0, SPEED_LIMIT),
            WhitewaterEdit::FoamLifetimeFrom(v) | WhitewaterEdit::FoamLifetimeTo(v) => {
                between(name, *v, 0.0, LIFETIME_LIMIT)
            }
            WhitewaterEdit::Buoyancy(v) => between(name, *v, -BUOYANCY_LIMIT, BUOYANCY_LIMIT),
            WhitewaterEdit::BubbleDrag(v) | WhitewaterEdit::SprayDrag(v) => {
                between(name, *v, 0.0, DRAG_LIMIT)
            }
            WhitewaterEdit::Color(c) => c.check(),
            WhitewaterEdit::MaxParticles(v) if *v > PARTICLE_LIMIT => {
                Err(format!("{name} must be at most {PARTICLE_LIMIT}"))
            }
            WhitewaterEdit::Size(v) => between(name, *v, 0.0, SIZE_LIMIT),
            WhitewaterEdit::SizeRandom(v) => between(name, *v, 0.0, 1.0),
            WhitewaterEdit::Show(kind, _) if *kind >= KINDS as usize => Err(format!(
                "A whitewater has {KINDS} kinds, 0 to {}",
                KINDS - 1
            )),
            _ => Ok(()),
        }
    }

    /// A range keeps its order: the end that isn't set moves with the
    /// one that is when they would cross.
    pub fn apply(&self, w: &mut Whitewater) {
        match self {
            WhitewaterEdit::Source(v) => w.source = Some(*v),
            WhitewaterEdit::Enabled(v) => w.enabled = *v,
            WhitewaterEdit::WaveCrestRate(v) => w.wave_crest_rate = *v,
            WhitewaterEdit::TrappedAirRate(v) => w.trapped_air_rate = *v,
            WhitewaterEdit::WaveCrestFrom(v) => set_from(&mut w.wave_crest_range, *v),
            WhitewaterEdit::WaveCrestTo(v) => set_to(&mut w.wave_crest_range, *v),
            WhitewaterEdit::TrappedAirFrom(v) => set_from(&mut w.trapped_air_range, *v),
            WhitewaterEdit::TrappedAirTo(v) => set_to(&mut w.trapped_air_range, *v),
            WhitewaterEdit::SpeedFrom(v) => set_from(&mut w.speed_range, *v),
            WhitewaterEdit::SpeedTo(v) => set_to(&mut w.speed_range, *v),
            WhitewaterEdit::FoamLifetimeFrom(v) => set_from(&mut w.foam_lifetime, *v),
            WhitewaterEdit::FoamLifetimeTo(v) => set_to(&mut w.foam_lifetime, *v),
            WhitewaterEdit::Buoyancy(v) => w.buoyancy = *v,
            WhitewaterEdit::BubbleDrag(v) => w.bubble_drag = *v,
            WhitewaterEdit::SprayDrag(v) => w.spray_drag = *v,
            WhitewaterEdit::MaxParticles(v) => w.max_particles = *v,
            WhitewaterEdit::Seed(v) => w.seed = *v,
            WhitewaterEdit::Size(v) => w.size = *v,
            WhitewaterEdit::SizeRandom(v) => w.size_random = *v,
            WhitewaterEdit::Show(kind, v) => {
                if let Some(s) = w.shown.get_mut(*kind) {
                    *s = *v;
                }
            }
            WhitewaterEdit::Color(c) => c.apply(&mut w.color_by),
        }
    }
}

impl Item {
    /// Its whitewater settings, when it is a Whitewater (a mesh item).
    pub fn whitewater(&self) -> Option<&Whitewater> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::Whitewater(w)) => Some(w),
            _ => None,
        }
    }
    pub fn whitewater_mut(&mut self) -> Option<&mut Whitewater> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::Whitewater(w)) => Some(w),
            _ => None,
        }
    }
    pub fn is_whitewater(&self) -> bool {
        self.whitewater().is_some()
    }
    /// Whether whitewater can be made from it: a liquid (a material body
    /// of type Liquid).
    pub fn can_make_whitewater(&self) -> bool {
        self.is_liquid()
    }
    /// Whether it is a liquid (a material body of type Liquid), which a
    /// Smoke Flow force can follow and rules can read as a field.
    pub fn is_liquid(&self) -> bool {
        self.continuum().is_some_and(|c| c.kind.is_flip())
    }
}

impl Scene {
    /// The Whitewater items, in item order.
    pub fn whitewaters(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.is_whitewater())
    }

    /// Adds a Whitewater made from `liquid`, at the origin, named after
    /// it. The selection is left alone.
    pub fn add_whitewater(&mut self, liquid: u64) -> Result<u64> {
        let src = self.item(liquid).ok_or("There is no liquid item")?;
        if !src.can_make_whitewater() {
            return Err(format!("{} isn't a liquid", src.name));
        }
        let name = self.free_name(&format!("{} {WHITEWATER_SUFFIX}", src.name));
        self.new_mesh_named(Some(name))?;
        let item = self.items.last_mut().expect("just added");
        item.common.physics = Some(Box::new(PhysicsData::Whitewater(Whitewater {
            source: Some(liquid),
            ..Whitewater::default()
        })));
        Ok(item.id)
    }

    /// The liquid whitewater `item` is made from, when it is enabled and
    /// names one that is: what its solver simulates.
    pub fn whitewater_liquid(&self, item: &Item) -> Option<&Item> {
        let w = item.whitewater().filter(|w| w.enabled)?;
        let liquid = self.item(w.source?)?;
        let enabled = liquid.continuum().is_some_and(|c| c.enabled);
        (liquid.can_make_whitewater() && enabled).then_some(liquid)
    }

    /// Why whitewater `id` makes nothing, if it can't (its panel shows
    /// it); `None` when it can, is switched off or isn't a Whitewater.
    pub fn whitewater_problem(&self, id: u64) -> Option<String> {
        let w = self.item(id)?.whitewater().filter(|w| w.enabled)?;
        let Some(liquid) = w.source.and_then(|s| self.item(s)) else {
            return Some("Pick the liquid it is made from".into());
        };
        let Some(c) = liquid.continuum().filter(|c| c.kind.is_flip()) else {
            return Some(format!("{} isn't a liquid", liquid.name));
        };
        if !c.enabled {
            return Some(format!("{} is switched off", liquid.name));
        }
        if self.solver_of_continuum(liquid).is_none() {
            return Some(format!("{} has no Dynamics Solver", liquid.name));
        }
        None
    }
}
