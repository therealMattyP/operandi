//! Sand, snow, soil and liquids (physics stages 8 and 10, core side): a
//! closed mesh item whose inside the simulation fills with material.
//! Sand, snow, soil and the material-point liquid run on the MPM solver
//! (`operandi-physics` `mpm_world.rs`); Liquid runs on the FLIP solver
//! (`flip_world.rs`), which keeps its volume like water does.
//!
//! The mesh is where the material starts: at the solver's start frame its
//! inside is filled with points (or liquid particles). The document keeps
//! the mesh as it is; at any frame a solver has simulated, the shown scene
//! (`meshops/evaluate.rs`, through `physics_particles::with_particles`)
//! replaces the mesh with one point per material point, carrying the maps
//! a Replicator reads, so a Replicator can put a pebble on every grain.
//!
//! With Grow the material moves freely and the solver follows it. Without,
//! it moves inside a box (its domain), the mesh's bounds grown by Domain
//! Margin unless the box is given; the box's sides are walls.
//!
//! Scene data only, like `physics_cloth.rs`. Every name, default and range
//! here is Operandi's own and *provisional* (PHYS-Q20 in
//! docs/SPECIFICATION_QUESTIONS.md).
use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::physics_values::GivenValues;
// The presets live in their own file; other crates reach them here.
pub use crate::physics::physics_continua_presets::{
    CONTINUUM_PRESETS, ContinuumPreset, MaterialValues, continuum_preset,
};
pub use crate::physics_continua_melting::{ContinuumMelting, MeltingEdit};
use crate::physics_items::PhysicsData;
use crate::scene::{Item, Scene};

/// What a material body is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContinuumKind {
    /// Dry sand (MPM): piles at its friction angle.
    #[default]
    Sand,
    /// Snow (MPM): packs, breaks into clumps.
    Snow,
    /// Damp soil (MPM): sand that sticks together.
    Soil,
    /// A thick liquid on the MPM solver (slightly squeezable, viscous):
    /// mud, honey, slime.
    Slurry,
    /// A liquid on the FLIP solver: keeps its volume, splashes.
    Liquid,
    /// A purely elastic solid (MPM): jelly, rubber, foam. It springs back
    /// to its shape however far it is pushed and never gives for good.
    Jelly,
}

impl ContinuumKind {
    pub const ALL: [ContinuumKind; 6] = [
        ContinuumKind::Sand,
        ContinuumKind::Snow,
        ContinuumKind::Soil,
        ContinuumKind::Slurry,
        ContinuumKind::Liquid,
        ContinuumKind::Jelly,
    ];
    pub fn word(self) -> &'static str {
        match self {
            ContinuumKind::Sand => "sand",
            ContinuumKind::Snow => "snow",
            ContinuumKind::Soil => "soil",
            ContinuumKind::Slurry => "slurry",
            ContinuumKind::Liquid => "liquid",
            ContinuumKind::Jelly => "jelly",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ContinuumKind::Sand => "Sand",
            ContinuumKind::Snow => "Snow",
            ContinuumKind::Soil => "Soil",
            ContinuumKind::Slurry => "Slurry",
            ContinuumKind::Liquid => "Liquid",
            ContinuumKind::Jelly => "Jelly",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL
            .into_iter()
            .find(|k| k.word().eq_ignore_ascii_case(word) || k.label().eq_ignore_ascii_case(word))
    }
    /// Whether it runs on the FLIP solver (else MPM).
    pub fn is_flip(self) -> bool {
        self == ContinuumKind::Liquid
    }
    /// Degrees; sand and soil only.
    pub fn default_friction_angle(self) -> f64 {
        self.own_values().friction_angle
    }
    /// Whether it is a solid on the MPM solver (sand, snow, soil, jelly):
    /// only those have a stiffness and a Poisson's ratio, and only those
    /// can melt.
    pub fn is_mpm_solid(self) -> bool {
        matches!(
            self,
            ContinuumKind::Sand | ContinuumKind::Snow | ContinuumKind::Soil | ContinuumKind::Jelly
        )
    }
}

/// How an MPM body's substeps are solved (`operandi_physics::MpmSolver`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContinuumMethod {
    /// MLS-MPM: stress from the material's stiffness; substeps follow its
    /// sound speed (stiff material, many substeps).
    #[default]
    Mls,
    /// Position-based MPM: the material's shape is relaxed a few times a
    /// substep, so substeps only follow its motion. Faster for sand and
    /// soil; Stiffness and Bulk Modulus are left aside.
    PositionBased,
}

impl ContinuumMethod {
    pub const ALL: [ContinuumMethod; 2] = [ContinuumMethod::Mls, ContinuumMethod::PositionBased];
    pub fn word(self) -> &'static str {
        match self {
            ContinuumMethod::Mls => "mls",
            ContinuumMethod::PositionBased => "positionBased",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ContinuumMethod::Mls => "MLS",
            ContinuumMethod::PositionBased => "Position Based",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL
            .into_iter()
            .find(|m| m.word().eq_ignore_ascii_case(word) || m.label().eq_ignore_ascii_case(word))
    }
}

/// Relaxations a substep with the position-based method unless set.
pub const DEFAULT_ITERATIONS: u32 = 4;
/// At most this many (the solver's own limit,
/// `operandi_physics::MAX_PB_ITERATIONS`, checked in the adapter).
pub const MAX_ITERATIONS: u32 = 64;

/// A material body's settings (`PhysicsData::Continuum` on a mesh item).
/// SI units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContinuumSettings {
    /// The Dynamics Solver it belongs to; `None` is the scene's first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solver: Option<u64>,
    /// Switched off without deleting it.
    pub enabled: bool,
    pub kind: ContinuumKind,
    /// Metres between points (MPM) or along a voxel (FLIP). Smaller is
    /// finer and much slower: half the size is eight times the points.
    pub resolution: f64,
    /// Metres the domain reaches past the mesh's bounds on every side.
    pub domain_margin: f64,
    /// The domain's corners in world space; `None` grows the mesh's
    /// bounds by Domain Margin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain_min: Option<DVec3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain_max: Option<DVec3>,
    /// The domain has no walls: the material goes on past it and the grid
    /// follows. Off in files from before it (native version 155).
    #[serde(
        default = "crate::physics_smoke::held",
        skip_serializing_if = "crate::physics_smoke::is_held"
    )]
    pub grow: bool,
    /// m/s the material starts with, world space.
    pub velocity: DVec3,
    pub gravity_scale: f64,
    /// Collide with the rigid bodies: they push it aside.
    pub collide: bool,
    /// And it pushes Dynamic bodies back. Off in files from before it
    /// (native version 156; a liquid's from before 159, when liquid
    /// learned to).
    #[serde(
        default = "crate::physics_smoke::held",
        skip_serializing_if = "crate::physics_smoke::is_held"
    )]
    pub push_bodies: bool,
    /// Friction against walls and bodies (MPM).
    pub friction: f64,
    /// Degrees: how steep sand and soil pile.
    pub friction_angle: f64,
    /// Pa: how much soil holds together.
    pub cohesion: f64,
    /// Pa, Young's modulus (MPM solids); 0 is the material's own.
    pub stiffness: f64,
    /// kg/m³; 0 is the material's own.
    pub density: f64,
    /// Pa·s (Slurry).
    pub viscosity: f64,
    /// 1 lively, 0 calm (Liquid).
    pub flip_ratio: f64,
    /// Liquid sticks to bodies instead of sliding (Liquid).
    pub no_slip: bool,
    /// The domain's top is open (Liquid): liquid leaving it is gone.
    pub open_top: bool,
    /// Liquid keeps its swirls and turns (APIC transfer); off is the
    /// FLIP/PIC blend that Splashiness sets.
    #[serde(skip_serializing_if = "is_true")]
    pub apic: bool,
    /// Keeps the particles even through the liquid (Liquid): refills
    /// voxels that ran thin, thins crowded ones, and moves particles into
    /// the holes of thin stretching sheets.
    #[serde(skip_serializing_if = "is_true")]
    pub reseed: bool,
    /// N/m (Liquid; water is 0.073): pulls drops round and holds thin
    /// streams together. 0 is none.
    #[serde(skip_serializing_if = "is_zero_tension")]
    pub surface_tension: f64,
    /// Pa·s (Liquid; water is 0.001, maple syrup about 0.2, honey 2 to
    /// 10): thick liquid flows slowly, folds and coils. 0 is none, as in
    /// files from before it (native version 202). Slurry's is `viscosity`.
    #[serde(skip_serializing_if = "is_zero_tension")]
    pub liquid_viscosity: f64,
    /// kg/m³ (Liquid): how heavy it is (water 1000, syrup about 1330).
    /// Viscosity and surface tension act on this much mass and bodies
    /// float against it. Water in files from before it (native version
    /// 202). The MPM types' is `density`.
    #[serde(skip_serializing_if = "is_water_density")]
    pub liquid_density: f64,
    /// N/m (Liquid; oil on water about 0.03): where parts of the liquid
    /// whose particles carry different `density` values meet, it pulls the
    /// border between them smooth and round. 0 is none (PHYS-Q73).
    #[serde(skip_serializing_if = "is_zero_tension")]
    pub interface_tension: f64,
    /// Seconds (Liquid): how readily parts of different `density` unmix,
    /// the lighter drifting up through the mix and the heavier down. 0
    /// keeps them mixed where they were stirred, as milk in coffee
    /// (PHYS-Q73).
    #[serde(skip_serializing_if = "is_zero_tension")]
    pub separation: f64,
    /// Liquid: the mesh is a source, kept full of liquid from Keep Full
    /// Start to Keep Full End, and what leaves it at Velocity pours on: a
    /// tap or a nozzle (PHYS-Q61, `scene-features/keep_full.feature`). Off
    /// fills the mesh once, at the start.
    #[serde(skip_serializing_if = "is_false")]
    pub keep_full: bool,
    /// The first frame the source fills (`None`: the solver's start, and
    /// the mesh starts full). With a frame, the mesh starts empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_full_start: Option<i32>,
    /// The last frame it fills (`None`: to the solver's end).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_full_end: Option<i32>,
    /// Voxels of particles under the surface (Liquid); the liquid deeper
    /// down is kept on the grid, which is far cheaper. 0 is off
    /// (particles everywhere), else 2 to 16.
    #[serde(skip_serializing_if = "is_zero_band")]
    pub narrow_band: u32,
    /// Faster liquid takes more steps (Liquid): none moves it further than
    /// this many voxels (the CFL number). The old value in files from
    /// before it (native version 158, `physics_smoke::OLD_CFL`).
    #[serde(
        default = "crate::physics_smoke::old_cfl",
        skip_serializing_if = "crate::physics_smoke::is_old_cfl"
    )]
    pub cfl: f64,
    /// The most steps per frame, however fast the liquid (Liquid). The
    /// old value in files from before it (native version 158).
    #[serde(
        default = "crate::physics_smoke::old_max_substeps",
        skip_serializing_if = "crate::physics_smoke::is_old_max_substeps"
    )]
    pub max_substeps: u32,
    // The material laws' finer settings (native version 116). `None` is
    // the type's own value (`ContinuumKind::own_values`), so a body made
    // before them, or never given one, keeps simulating as it did and its
    // file doesn't change; a preset or an edit writes the number.
    /// Poisson's ratio, 0 to under 0.5 (sand, snow, soil).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poisson_ratio: Option<f64>,
    /// Snow: the share it can be squeezed before it gives for good.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critical_compression: Option<f64>,
    /// Snow: the share it can be pulled before it breaks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critical_stretch: Option<f64>,
    /// Snow: how much harder packed snow gets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hardening: Option<f64>,
    /// Pa, how hard Slurry resists being squeezed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bulk_modulus: Option<f64>,
    /// How the MPM solver solves it (native version 126); Liquid (FLIP)
    /// leaves it aside.
    #[serde(skip_serializing_if = "is_mls")]
    pub method: ContinuumMethod,
    /// Relaxations a substep with the position-based method.
    #[serde(skip_serializing_if = "is_default_iterations")]
    pub iterations: u32,
    /// Simulation values every point starts with (physics_values.rs,
    /// native version 162); sand, snow, soil and slurry only.
    #[serde(skip_serializing_if = "GivenValues::is_empty")]
    pub values: GivenValues,
    /// It melts when hot and sets when it cools
    /// (`physics_continua_melting.rs`); MPM solids with the MLS method.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melting: Option<ContinuumMelting>,
    /// Liquid: starts with its mesh full of liquid. Off, it starts empty
    /// and the mesh only sets the domain
    /// (`scene-features/liquid_take.feature`).
    #[serde(skip_serializing_if = "is_true")]
    pub fill_mesh: bool,
    /// Liquid: the Particles item, Material Body or cloth whose elements
    /// it takes in (PHYS-Q51, `scene-features/liquid_take.feature`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub take_from: Option<u64>,
    /// Liquid: the value that turns an element of Take In From into
    /// liquid when it is above 0.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub take_by: String,
    /// Shows the points in colours by a value (only the drawing).
    #[serde(skip_serializing_if = "crate::physics_point_values::ColorByValue::is_default")]
    pub color_by: Box<crate::physics_point_values::ColorByValue>,
}

fn is_mls(value: &ContinuumMethod) -> bool {
    *value == ContinuumMethod::Mls
}

fn is_default_iterations(value: &u32) -> bool {
    *value == DEFAULT_ITERATIONS
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_zero_tension(value: &f64) -> bool {
    *value == 0.0
}

fn is_water_density(value: &f64) -> bool {
    *value == WATER_DENSITY
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero_band(value: &u32) -> bool {
    *value == 0
}

/// The hardening a new snow body starts with: the type's own value
/// (Stomakhin et al.'s reference, 10). It was 7 while packed snow grew as
/// strong in tension as it grew stiff, so a snowball at 10 bounced off a
/// wall whole. Now that packed snow breaks in tension as fresh snow does,
/// a 10 cm ball (4 mm points) at 6 m/s leaves 15 % of itself on the wall
/// and at 15 m/s bursts, leaving 6 %; at 7 nothing stays, because looser
/// snow packs too little to hold. Bodies saved with 7 keep it;
/// *provisional*.
pub const NEW_SNOW_HARDENING: f64 = 10.0;

impl Default for ContinuumSettings {
    fn default() -> Self {
        Self {
            solver: None,
            enabled: true,
            kind: ContinuumKind::Sand,
            resolution: 0.05,
            domain_margin: 1.0,
            domain_min: None,
            domain_max: None,
            grow: true,
            velocity: DVec3::ZERO,
            gravity_scale: 1.0,
            collide: true,
            push_bodies: true,
            friction: 0.5,
            friction_angle: 30.0,
            cohesion: 2000.0,
            stiffness: 0.0,
            density: 0.0,
            viscosity: 1.0,
            flip_ratio: 0.95,
            no_slip: false,
            open_top: false,
            apic: true,
            reseed: true,
            surface_tension: 0.0,
            liquid_viscosity: 0.0,
            interface_tension: 0.0,
            separation: 0.0,
            liquid_density: WATER_DENSITY,
            keep_full: false,
            keep_full_start: None,
            keep_full_end: None,
            narrow_band: 0,
            cfl: crate::physics_smoke::DEFAULT_CFL,
            max_substeps: crate::physics_smoke::DEFAULT_MAX_SUBSTEPS,
            poisson_ratio: None,
            critical_compression: None,
            critical_stretch: None,
            hardening: None,
            bulk_modulus: None,
            method: ContinuumMethod::Mls,
            iterations: DEFAULT_ITERATIONS,
            values: GivenValues::new(),
            melting: None,
            fill_mesh: true,
            take_from: None,
            take_by: String::new(),
            color_by: Default::default(),
        }
    }
}

impl ContinuumSettings {
    /// A new body of `kind` with that kind's defaults; new snow writes its
    /// hardening (`NEW_SNOW_HARDENING`).
    pub fn of(kind: ContinuumKind) -> Self {
        Self {
            kind,
            hardening: (kind == ContinuumKind::Snow).then_some(NEW_SNOW_HARDENING),
            friction_angle: kind.default_friction_angle(),
            friction: if matches!(kind, ContinuumKind::Slurry | ContinuumKind::Liquid) {
                0.0
            } else {
                0.5
            },
            ..Self::default()
        }
    }

    /// The material values the solver uses: each setting where it is
    /// given, else the type's own (stiffness and density 0 included).
    pub fn material_values(&self) -> MaterialValues {
        let own = self.kind.own_values();
        let given = |v: f64, own: f64| if v > 0.0 { v } else { own };
        MaterialValues {
            youngs_modulus: given(self.stiffness, own.youngs_modulus),
            poisson_ratio: self.poisson_ratio.unwrap_or(own.poisson_ratio),
            density: given(self.density, own.density),
            friction_angle: self.friction_angle,
            cohesion: self.cohesion,
            critical_compression: (self.critical_compression).unwrap_or(own.critical_compression),
            critical_stretch: self.critical_stretch.unwrap_or(own.critical_stretch),
            hardening: self.hardening.unwrap_or(own.hardening),
            bulk_modulus: self.bulk_modulus.unwrap_or(own.bulk_modulus),
            viscosity: self.viscosity,
        }
    }

    /// These settings with every "the type's own" value written out as
    /// the number it stands for, so a form can show it. Simulates the
    /// same as `self`, as long as the type doesn't change.
    pub fn resolved(&self) -> Self {
        let v = self.material_values();
        let solid = self.kind.is_mpm_solid();
        Self {
            stiffness: if solid {
                v.youngs_modulus
            } else {
                self.stiffness
            },
            density: if self.kind.is_flip() {
                self.density
            } else {
                v.density
            },
            poisson_ratio: Some(v.poisson_ratio),
            critical_compression: Some(v.critical_compression),
            critical_stretch: Some(v.critical_stretch),
            hardening: Some(v.hardening),
            bulk_modulus: Some(v.bulk_modulus),
            ..self.clone()
        }
    }

    /// Whether any of the finer material settings (version 116) is set.
    pub fn has_fine_material_settings(&self) -> bool {
        self.poisson_ratio.is_some()
            || self.critical_compression.is_some()
            || self.critical_stretch.is_some()
            || self.hardening.is_some()
            || self.bulk_modulus.is_some()
    }

    /// The domain box around world bounds `lo`..`hi` of the mesh.
    pub fn domain(&self, lo: DVec3, hi: DVec3) -> (DVec3, DVec3) {
        let m = DVec3::splat(self.domain_margin);
        (
            self.domain_min.unwrap_or(lo - m),
            self.domain_max.unwrap_or(hi + m),
        )
    }
}

/// One change to a material body.
#[derive(Clone, Debug, PartialEq)]
pub enum ContinuumEdit {
    Solver(Option<u64>),
    Enabled(bool),
    Kind(ContinuumKind),
    Resolution(f64),
    DomainMargin(f64),
    /// Both corners, or `None` for the automatic box.
    Domain(Option<(DVec3, DVec3)>),
    /// The domain has no walls.
    Grow(bool),
    Velocity(DVec3),
    GravityScale(f64),
    Collide(bool),
    /// It pushes the Dynamic bodies it touches.
    PushBodies(bool),
    Friction(f64),
    FrictionAngle(f64),
    Cohesion(f64),
    Stiffness(f64),
    Density(f64),
    Viscosity(f64),
    FlipRatio(f64),
    NoSlip(bool),
    OpenTop(bool),
    Apic(bool),
    Reseed(bool),
    SurfaceTension(f64),
    LiquidViscosity(f64),
    LiquidDensity(f64),
    InterfaceTension(f64),
    Separation(f64),
    /// Liquid: the mesh is a source that stays full.
    KeepFull(bool),
    /// Liquid: the source's first and last frame (`None`: the solver's).
    KeepFullStart(Option<i32>),
    KeepFullEnd(Option<i32>),
    NarrowBand(u32),
    /// Liquid: the CFL number.
    Cfl(f64),
    /// Liquid: the most steps per frame.
    MaxSubsteps(u32),
    /// `None` puts each of these back to the type's own value.
    PoissonRatio(Option<f64>),
    CriticalCompression(Option<f64>),
    CriticalStretch(Option<f64>),
    Hardening(Option<f64>),
    BulkModulus(Option<f64>),
    Method(ContinuumMethod),
    Iterations(u32),
    /// A simulation value, or `None` to take it away.
    Value(String, Option<f64>),
    /// Melting on (the default melting settings when it had none) or off
    /// (its settings go), and one melting setting
    /// (`physics_continua_melting.rs`).
    Melts(bool),
    Melting(MeltingEdit),
    /// Liquid: start with the mesh full.
    FillMesh(bool),
    /// Liquid: the item whose elements it takes in, or `None`.
    TakeFrom(Option<u64>),
    /// Liquid: the value it takes them in by; empty is none.
    TakeBy(String),
    /// Fills the type and every material value from a preset
    /// (`physics_continua_presets.rs`); the values stay editable.
    Preset(&'static ContinuumPreset),
    Color(crate::physics_point_values::ColorEdit),
}

/// Metres: the finest and coarsest Resolution. A tenth of a millimetre
/// lets a liquid be as fine as a real milk drop needs (a 4 mm drop is
/// about 25 voxels across at 0.16 mm); the solvers' own voxel limits
/// still stop a domain that is too big for it.
pub const RESOLUTION_RANGE: (f64, f64) = (1.0e-4, 10.0);

/// Poisson's ratio stays under 0.5: at 0.5 the material can't change
/// volume and the Lamé λ = Eν/((1+ν)(1−2ν)) goes to infinity.
pub const MAX_POISSON_RATIO: f64 = 0.49;

/// N/m: well past any real liquid (mercury is about 0.49); a guard
/// against typos, not physics.
pub const MAX_SURFACE_TENSION: f64 = 10.0;
/// Seconds: the most Separation a liquid takes.
pub const MAX_SEPARATION: f64 = 10.0;

/// The deepest narrow band, voxels: the solver's own limit
/// (`operandi_physics::MAX_NARROW_BAND`, checked where the adapter builds
/// the solver's setup).
pub const MAX_NARROW_BAND: u32 = 16;

/// kg/m³: water, a liquid's density unless set. The most viscous liquid
/// (Pa·s) and the lightest and heaviest one (kg/m³): the solver's own
/// limits (`operandi_physics::WATER_DENSITY` and its neighbours, checked
/// where the adapter builds the solver's setup).
pub const WATER_DENSITY: f64 = 1000.0;
pub const MAX_LIQUID_VISCOSITY: f64 = 1.0e4;
pub const MIN_LIQUID_DENSITY: f64 = 1.0;
pub const MAX_LIQUID_DENSITY: f64 = 25_000.0;

fn between(name: &str, v: f64, lo: f64, hi: f64) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be between {lo} and {hi}"))
    }
}

impl ContinuumEdit {
    pub fn label(&self) -> &'static str {
        match self {
            ContinuumEdit::Solver(_) => "Material Solver",
            ContinuumEdit::Enabled(_) => "Material Enabled",
            ContinuumEdit::Kind(_) => "Material Type",
            ContinuumEdit::Resolution(_) => "Resolution",
            ContinuumEdit::DomainMargin(_) => "Domain Margin",
            ContinuumEdit::Domain(_) => "Domain",
            ContinuumEdit::Grow(_) => "Grow Domain",
            ContinuumEdit::Velocity(_) => "Start Velocity",
            ContinuumEdit::GravityScale(_) => "Gravity Scale",
            ContinuumEdit::Collide(_) => "Material Collisions",
            ContinuumEdit::PushBodies(_) => "Push Bodies",
            ContinuumEdit::Friction(_) => "Material Friction",
            ContinuumEdit::FrictionAngle(_) => "Friction Angle",
            ContinuumEdit::Cohesion(_) => "Cohesion",
            ContinuumEdit::Stiffness(_) => "Stiffness",
            ContinuumEdit::Density(_) => "Density",
            ContinuumEdit::Viscosity(_) => "Viscosity",
            ContinuumEdit::FlipRatio(_) => "Splashiness",
            ContinuumEdit::NoSlip(_) => "Sticky Walls",
            ContinuumEdit::OpenTop(_) => "Open Top",
            ContinuumEdit::Color(c) => c.label(),
            ContinuumEdit::Apic(_) => "Keep Swirls",
            ContinuumEdit::Reseed(_) => "Even Particles",
            ContinuumEdit::SurfaceTension(_) => "Surface Tension",
            ContinuumEdit::LiquidViscosity(_) => "Liquid Viscosity",
            ContinuumEdit::LiquidDensity(_) => "Liquid Density",
            ContinuumEdit::InterfaceTension(_) => "Interface Tension",
            ContinuumEdit::Separation(_) => "Separation",
            ContinuumEdit::KeepFull(_) => "Keep Full",
            ContinuumEdit::KeepFullStart(_) => "Keep Full Start",
            ContinuumEdit::KeepFullEnd(_) => "Keep Full End",
            ContinuumEdit::NarrowBand(_) => "Narrow Band",
            ContinuumEdit::Cfl(_) => "Liquid CFL Number",
            ContinuumEdit::MaxSubsteps(_) => "Liquid Max Substeps",
            ContinuumEdit::PoissonRatio(_) => "Poisson's Ratio",
            ContinuumEdit::CriticalCompression(_) => "Critical Compression",
            ContinuumEdit::CriticalStretch(_) => "Critical Stretch",
            ContinuumEdit::Hardening(_) => "Hardening",
            ContinuumEdit::BulkModulus(_) => "Bulk Modulus",
            ContinuumEdit::Method(_) => "Material Method",
            ContinuumEdit::Iterations(_) => "Iterations",
            ContinuumEdit::Preset(_) => "Material Preset",
            ContinuumEdit::Value(..) => "Material Value",
            ContinuumEdit::Melts(_) => "Melts",
            ContinuumEdit::Melting(m) => m.label(),
            ContinuumEdit::FillMesh(_) => "Fill Mesh",
            ContinuumEdit::TakeFrom(_) => "Take In From",
            ContinuumEdit::TakeBy(_) => "Take In by Value",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        match self {
            ContinuumEdit::Color(c) => c.check(),
            ContinuumEdit::Resolution(v) => {
                between("Resolution", *v, RESOLUTION_RANGE.0, RESOLUTION_RANGE.1)
            }
            ContinuumEdit::DomainMargin(v) => between("Domain Margin", *v, 0.0, 1.0e3),
            ContinuumEdit::Domain(Some((lo, hi))) => {
                if lo.is_finite() && hi.is_finite() && lo.cmplt(*hi).all() {
                    Ok(())
                } else {
                    Err("The domain's min corner must be below its max on every axis".into())
                }
            }
            ContinuumEdit::Velocity(v) if !v.is_finite() => {
                Err("Start Velocity must be finite".into())
            }
            ContinuumEdit::GravityScale(v) => between("Gravity Scale", *v, -1.0e3, 1.0e3),
            ContinuumEdit::Friction(v) => between("Friction", *v, 0.0, 10.0),
            ContinuumEdit::FrictionAngle(v) => between("Friction Angle", *v, 0.0, 89.0),
            ContinuumEdit::Cohesion(v) => between("Cohesion", *v, 0.0, 1.0e8),
            ContinuumEdit::Stiffness(v) => between("Stiffness", *v, 0.0, 1.0e10),
            ContinuumEdit::Density(v) => between("Density", *v, 0.0, 1.0e5),
            ContinuumEdit::Viscosity(v) => between("Viscosity", *v, 0.0, 1.0e5),
            ContinuumEdit::FlipRatio(v) => between("Splashiness", *v, 0.0, 1.0),
            ContinuumEdit::SurfaceTension(v) => {
                between("Surface Tension", *v, 0.0, MAX_SURFACE_TENSION)
            }
            ContinuumEdit::LiquidViscosity(v) => {
                between("Liquid Viscosity", *v, 0.0, MAX_LIQUID_VISCOSITY)
            }
            ContinuumEdit::LiquidDensity(v) => {
                between("Liquid Density", *v, MIN_LIQUID_DENSITY, MAX_LIQUID_DENSITY)
            }
            ContinuumEdit::InterfaceTension(v) => {
                between("Interface Tension", *v, 0.0, MAX_SURFACE_TENSION)
            }
            ContinuumEdit::Separation(v) => between("Separation", *v, 0.0, MAX_SEPARATION),
            ContinuumEdit::NarrowBand(v) if *v == 1 || *v > MAX_NARROW_BAND => Err(format!(
                "Narrow Band must be 0 (off) or 2 to {}",
                MAX_NARROW_BAND
            )),
            ContinuumEdit::Cfl(v) => between(
                "CFL Number",
                *v,
                crate::physics_smoke::MIN_CFL,
                crate::physics_smoke::MAX_CFL,
            ),
            ContinuumEdit::MaxSubsteps(v)
                if !(1..=crate::physics_smoke::MAX_SUBSTEPS).contains(v) =>
            {
                Err("Max Substeps must be between 1 and 64".into())
            }
            ContinuumEdit::PoissonRatio(Some(v)) => {
                between("Poisson's Ratio", *v, 0.0, MAX_POISSON_RATIO)
            }
            ContinuumEdit::CriticalCompression(Some(v)) => {
                between("Critical Compression", *v, 1.0e-4, 0.9)
            }
            ContinuumEdit::CriticalStretch(Some(v)) => between("Critical Stretch", *v, 0.0, 1.0),
            ContinuumEdit::Hardening(Some(v)) => between("Hardening", *v, 0.0, 100.0),
            ContinuumEdit::BulkModulus(Some(v)) => between("Bulk Modulus", *v, 1.0, 1.0e10),
            ContinuumEdit::Iterations(v) if !(1..=MAX_ITERATIONS).contains(v) => {
                Err(format!("Iterations must be between 1 and {MAX_ITERATIONS}"))
            }
            ContinuumEdit::Value(name, v) => crate::physics_values::check(name, *v),
            ContinuumEdit::Melting(m) => m.check(),
            // A value rules set, as Emit From Elements reads.
            ContinuumEdit::TakeBy(name) if !name.is_empty() => {
                crate::physics_values::check(name, None)
            }
            _ => Ok(()),
        }
    }

    pub fn apply(&self, c: &mut ContinuumSettings) {
        match self {
            ContinuumEdit::Solver(v) => c.solver = *v,
            ContinuumEdit::Enabled(v) => c.enabled = *v,
            ContinuumEdit::Kind(v) => c.kind = *v,
            ContinuumEdit::Resolution(v) => c.resolution = *v,
            ContinuumEdit::DomainMargin(v) => c.domain_margin = *v,
            ContinuumEdit::Grow(v) => c.grow = *v,
            ContinuumEdit::Domain(v) => {
                c.domain_min = v.map(|d| d.0);
                c.domain_max = v.map(|d| d.1);
                // A box given by its corners is there to hold the material.
                c.grow &= v.is_none();
            }
            ContinuumEdit::Velocity(v) => c.velocity = *v,
            ContinuumEdit::GravityScale(v) => c.gravity_scale = *v,
            ContinuumEdit::Collide(v) => c.collide = *v,
            ContinuumEdit::PushBodies(v) => c.push_bodies = *v,
            ContinuumEdit::Friction(v) => c.friction = *v,
            ContinuumEdit::FrictionAngle(v) => c.friction_angle = *v,
            ContinuumEdit::Cohesion(v) => c.cohesion = *v,
            ContinuumEdit::Stiffness(v) => c.stiffness = *v,
            ContinuumEdit::Density(v) => c.density = *v,
            ContinuumEdit::Viscosity(v) => c.viscosity = *v,
            ContinuumEdit::FlipRatio(v) => c.flip_ratio = *v,
            ContinuumEdit::NoSlip(v) => c.no_slip = *v,
            ContinuumEdit::OpenTop(v) => c.open_top = *v,
            ContinuumEdit::Color(e) => e.apply(&mut c.color_by),
            ContinuumEdit::Apic(v) => c.apic = *v,
            ContinuumEdit::Reseed(v) => c.reseed = *v,
            ContinuumEdit::SurfaceTension(v) => c.surface_tension = *v,
            ContinuumEdit::LiquidViscosity(v) => c.liquid_viscosity = *v,
            ContinuumEdit::LiquidDensity(v) => c.liquid_density = *v,
            ContinuumEdit::InterfaceTension(v) => c.interface_tension = *v,
            ContinuumEdit::Separation(v) => c.separation = *v,
            ContinuumEdit::KeepFull(v) => c.keep_full = *v,
            ContinuumEdit::KeepFullStart(v) => c.keep_full_start = *v,
            ContinuumEdit::KeepFullEnd(v) => c.keep_full_end = *v,
            ContinuumEdit::NarrowBand(v) => c.narrow_band = *v,
            ContinuumEdit::Cfl(v) => c.cfl = *v,
            ContinuumEdit::MaxSubsteps(v) => c.max_substeps = *v,
            ContinuumEdit::PoissonRatio(v) => c.poisson_ratio = *v,
            ContinuumEdit::CriticalCompression(v) => c.critical_compression = *v,
            ContinuumEdit::CriticalStretch(v) => c.critical_stretch = *v,
            ContinuumEdit::Hardening(v) => c.hardening = *v,
            ContinuumEdit::BulkModulus(v) => c.bulk_modulus = *v,
            ContinuumEdit::Method(v) => c.method = *v,
            ContinuumEdit::Iterations(v) => c.iterations = *v,
            ContinuumEdit::Preset(p) => p.apply(c),
            ContinuumEdit::Value(name, v) => crate::physics_values::set(&mut c.values, name, *v),
            ContinuumEdit::Melts(on) => {
                c.melting = on.then(|| c.melting.unwrap_or_default());
            }
            ContinuumEdit::Melting(m) => m.apply(c.melting.get_or_insert_with(Default::default)),
            ContinuumEdit::FillMesh(v) => c.fill_mesh = *v,
            ContinuumEdit::TakeFrom(v) => c.take_from = *v,
            ContinuumEdit::TakeBy(v) => c.take_by = v.clone(),
        }
    }
}

impl Item {
    /// Its material settings, when it is a material body (a mesh item).
    pub fn continuum(&self) -> Option<&ContinuumSettings> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::Continuum(c)) => Some(c),
            _ => None,
        }
    }
    pub fn continuum_mut(&mut self) -> Option<&mut ContinuumSettings> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::Continuum(c)) => Some(c),
            _ => None,
        }
    }
    pub fn is_continuum(&self) -> bool {
        self.continuum().is_some()
    }
    /// Whether the simulation shows it as points (a Particles item, a
    /// material body or a Whitewater).
    pub fn shows_simulated_points(&self) -> bool {
        self.is_particles() || self.is_continuum() || self.is_whitewater()
    }
}

impl Scene {
    /// The material bodies, in item order.
    pub fn continua(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.is_continuum())
    }
    /// The solver a material body belongs to: its own pick when that is
    /// still a solver, else the scene's first one.
    pub fn solver_of_continuum(&self, item: &Item) -> Option<u64> {
        let c = item.continuum()?;
        if let Some(id) = c.solver
            && self.item(id).is_some_and(|s| s.dynamics_solver().is_some())
        {
            return Some(id);
        }
        self.dynamics_solvers().next().map(|s| s.id)
    }
}

/// Whether a scene has a liquid whose mesh stays full (Keep Full, or its
/// frames): an older Operandi would fill it once
/// (`scene-features/keep_full.feature`).
pub(crate) fn has_keep_full(scene: &Scene) -> bool {
    scene
        .continua()
        .filter_map(Item::continuum)
        .any(|c| c.keep_full || c.keep_full_start.is_some() || c.keep_full_end.is_some())
}

/// Whether a scene has a liquid that starts empty (Fill Mesh off) or takes
/// in other elements: an older Operandi doesn't know the fields
/// (`scene-features/liquid_take.feature`).
pub(crate) fn has_liquid_takes(scene: &Scene) -> bool {
    scene
        .continua()
        .filter_map(Item::continuum)
        .any(|c| !c.fill_mesh || c.take_from.is_some() || !c.take_by.is_empty())
}

/// Whether the scene has a Jelly body (`scene-features/jelly.feature`):
/// Operandi before it can't read the type.
pub(crate) fn has_jelly(scene: &Scene) -> bool {
    scene
        .continua()
        .filter_map(Item::continuum)
        .any(|c| c.kind == ContinuumKind::Jelly)
}

/// Whether the scene has a liquid with Interface Tension or Separation
/// between parts of different density
/// (`scene-features/liquid_interface.feature`): an older Operandi would
/// leave the parts as they mix.
pub(crate) fn has_liquid_interface(scene: &Scene) -> bool {
    scene
        .continua()
        .filter_map(Item::continuum)
        .any(|c| c.interface_tension != 0.0 || c.separation != 0.0)
}
