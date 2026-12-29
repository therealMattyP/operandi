//! Smoke and fire (physics stage 9, core side). A **Smoke Domain** is a
//! VDB Volume item with `PhysicsData::SmokeDomain`: the box of air the
//! solver simulates (`operandi-physics` `smoke_world.rs`). **Smoke
//! sources** are mesh items or locators with `PhysicsData::SmokeSource`
//! that put density, heat and fuel into it. Fuel burns once it is hot
//! enough, so a source with fuel makes fire.
//!
//! Every simulated frame is written as a `.vdb` file (`vdb_write.rs`,
//! density, temperature, flame and fuel grids) in a folder of its own, and
//! the shown scene points the domain's volume at the current frame's file
//! (`with_smoke`), so the viewport draws it like any VDB cache and other
//! programs read the same files.
//!
//! The box sits on the domain item: Size wide and deep, centred on the
//! item's position, Size high upward from it. With Grow it is only where
//! the air starts: the solver follows the smoke past the open sides. Its rotation and scale are
//! ignored (the grid stays lined up with the world axes).
//!
//! Scene data only, like `physics_cloth.rs`. Every name, default and range
//! here is Operandi's own and *provisional* (PHYS-Q21 in
//! docs/SPECIFICATION_QUESTIONS.md).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::physics_items::PhysicsData;
use crate::scene::{Item, Scene};

/// The new domain item's name.
pub const DOMAIN_NAME: &str = "Smoke Domain";

/// A Smoke Domain's settings (`PhysicsData::SmokeDomain` on a VDB Volume
/// item). SI units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SmokeDomain {
    /// The Dynamics Solver it belongs to; `None` is the scene's first one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solver: Option<u64>,
    pub enabled: bool,
    /// Metres along a voxel's side.
    pub voxel_size: f64,
    /// Width, height and depth of the box, m.
    pub size: DVec3,
    /// m/s² per kelvin that hot air rises.
    pub buoyancy: f64,
    /// m/s² per unit of density that smoke sinks.
    pub weight: f64,
    /// Share of the smoke lost per second.
    pub fade: f64,
    /// Share of the heat lost per second.
    pub cooling: f64,
    /// How much small swirls are kept (vorticity confinement).
    pub swirl: f64,
    /// Rigid bodies, cloth, particles, sand and liquid block the air.
    pub collide: bool,
    /// The floor of the box is a wall (smoke spreads along it); the other
    /// sides are open.
    pub closed_floor: bool,
    /// The air goes on past the open sides: the box grows with the smoke.
    /// Off in files from before it (native version 155).
    #[serde(default = "held", skip_serializing_if = "is_held")]
    pub grow: bool,
    /// Kelvin above ambient at which fuel catches fire.
    pub ignition: f64,
    /// Fuel burned per second in a voxel hot enough.
    pub burn_rate: f64,
    /// Kelvin gained per unit of fuel burned.
    pub flame_heat: f64,
    /// Smoke made per unit of fuel burned.
    pub flame_smoke: f64,
    /// Gas made per unit of fuel burned: the fire swells and pushes the
    /// air around it away (0 doesn't, as before native version 201).
    #[serde(skip_serializing_if = "is_no_expansion")]
    pub expansion: f64,
    /// What Burn Rate means. New domains burn a share of their fuel;
    /// files from before native version 201 burn a fixed amount.
    #[serde(default = "fixed_burn", skip_serializing_if = "BurnMode::is_fixed")]
    pub burn_mode: BurnMode,
    /// Fuel this thick has no air left to burn with, so a rich fire burns
    /// only where air mixes in: a thin sheet around its fuel. 0 burns fuel
    /// wherever it is hot enough, as before native version 201.
    #[serde(skip_serializing_if = "is_no_rich_limit")]
    pub rich_limit: f64,
    /// Seconds the flame lasts once fuel burns: the air carries it on and
    /// it fades, so a thin burning sheet shows as tongues of flame. 0: the
    /// flame is only where fuel burns, as in files from before it.
    #[serde(skip_serializing_if = "is_no_rich_limit")]
    pub flame_life: f64,
    /// Metres a second the flame moves on through fuel beside it: the flame
    /// heats the fuel next to it to ignition, so a gas layer or a trail of
    /// fuel lit at one end burns along. 0: fuel catches only from the hot
    /// air, as in files from before it.
    #[serde(skip_serializing_if = "is_no_rich_limit")]
    pub flame_speed: f64,
    /// The fewest steps per frame.
    pub substeps: u32,
    /// Faster air takes more steps: none moves it further than this many
    /// voxels (the CFL number). [`OLD_CFL`] in files from before it (native
    /// version 158).
    #[serde(default = "old_cfl", skip_serializing_if = "is_old_cfl")]
    pub cfl: f64,
    /// The most steps per frame, however fast the air. [`OLD_MAX_SUBSTEPS`]
    /// in files from before it (native version 158).
    #[serde(
        default = "old_max_substeps",
        skip_serializing_if = "is_old_max_substeps"
    )]
    pub max_substeps: u32,
}

fn is_no_expansion(v: &f64) -> bool {
    *v == 0.0
}

fn is_no_rich_limit(v: &f64) -> bool {
    *v == 0.0
}

/// The thickest fuel a Rich Limit may name.
pub const MAX_RICH_LIMIT: f64 = 1.0e4;

/// The longest a flame may last, in seconds: the solver's own limit
/// (`operandi_physics::MAX_FLAME_LIFE`, checked where the adapter builds
/// the solver's setup).
pub const MAX_FLAME_LIFE: f64 = 10.0;

/// The fastest a flame may move on through fuel, in metres a second: the
/// solver's own limit (`operandi_physics::MAX_FLAME_SPEED`, checked where
/// the adapter builds the solver's setup).
pub const MAX_FLAME_SPEED: f64 = 20.0;

/// The most gas a unit of fuel may make: the solver's own limit
/// (`operandi_physics::MAX_SMOKE_EXPANSION`, checked where the adapter
/// builds the solver's setup).
pub const MAX_EXPANSION: f64 = 50.0;

/// What a fire's Burn Rate means (`operandi_physics::BurnMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BurnMode {
    /// Burn Rate units of fuel a second until none is left: a source that
    /// adds less than that burns all of it where it starts, a glowing ball.
    Fixed,
    /// Burn Rate is the share of the fuel that burns a second: the rest
    /// is carried on, so the flame trails off its source and dims towards
    /// its tip.
    #[default]
    Proportional,
}

impl BurnMode {
    pub const ALL: [BurnMode; 2] = [BurnMode::Proportional, BurnMode::Fixed];
    pub fn word(self) -> &'static str {
        match self {
            BurnMode::Fixed => "fixed",
            BurnMode::Proportional => "proportional",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            BurnMode::Fixed => "Fixed Amount",
            BurnMode::Proportional => "Share of Fuel",
        }
    }
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL
            .into_iter()
            .find(|m| m.word().eq_ignore_ascii_case(word) || m.label().eq_ignore_ascii_case(word))
    }
    pub fn is_fixed(&self) -> bool {
        *self == BurnMode::Fixed
    }
}

/// What a file that says nothing about the burn means: a fixed amount, as
/// every fire burned before native version 201.
pub(crate) fn fixed_burn() -> BurnMode {
    BurnMode::Fixed
}

/// What a file that says nothing about growing means: the domain holds
/// its smoke, as every one did.
pub(crate) fn held() -> bool {
    false
}

pub(crate) fn is_held(grow: &bool) -> bool {
    !*grow
}

/// The CFL number and the most steps per frame of every smoke domain and
/// liquid before they were settings: fine steps, as many as it takes.
pub const OLD_CFL: f64 = 2.0;
pub const OLD_MAX_SUBSTEPS: u32 = 64;
/// What new ones start with: half the steps, and at most four a frame
/// (what Blender's fluid domain starts with too).
pub const DEFAULT_CFL: f64 = 4.0;
pub const DEFAULT_MAX_SUBSTEPS: u32 = 4;
/// The CFL number's range.
pub const MIN_CFL: f64 = 0.5;
pub const MAX_CFL: f64 = 16.0;
/// The most steps per frame the solvers take
/// (`operandi_physics::MAX_SMOKE_SUBSTEPS` and `MAX_FLIP_SUBSTEPS`, checked
/// where the adapters build the descriptions).
pub const MAX_SUBSTEPS: u32 = 64;

pub(crate) fn old_cfl() -> f64 {
    OLD_CFL
}

pub(crate) fn is_old_cfl(v: &f64) -> bool {
    *v == OLD_CFL
}

pub(crate) fn old_max_substeps() -> u32 {
    OLD_MAX_SUBSTEPS
}

pub(crate) fn is_old_max_substeps(v: &u32) -> bool {
    *v == OLD_MAX_SUBSTEPS
}

impl Default for SmokeDomain {
    fn default() -> Self {
        Self {
            solver: None,
            enabled: true,
            voxel_size: 0.05,
            size: DVec3::new(2.0, 3.0, 2.0),
            buoyancy: 0.034,
            weight: 0.5,
            fade: 0.0,
            cooling: 0.5,
            swirl: 0.3,
            collide: true,
            closed_floor: true,
            grow: true,
            ignition: 150.0,
            burn_rate: 2.0,
            flame_heat: 400.0,
            flame_smoke: 0.5,
            expansion: 0.0,
            burn_mode: BurnMode::Proportional,
            rich_limit: 0.0,
            flame_life: 0.0,
            flame_speed: 0.0,
            substeps: 1,
            cfl: DEFAULT_CFL,
            max_substeps: DEFAULT_MAX_SUBSTEPS,
        }
    }
}

impl SmokeDomain {
    /// The box in world space for a domain item at `position`.
    pub fn box_at(&self, position: DVec3) -> (DVec3, DVec3) {
        let half = DVec3::new(self.size.x / 2.0, 0.0, self.size.z / 2.0);
        (position - half, position + half + DVec3::Y * self.size.y)
    }
    /// The domain an item scaled by `scale` simulates: scaling a domain
    /// makes its box bigger (Size times the scale), it doesn't stretch the
    /// smoke (PHYS-Q21, provisional).
    pub fn scaled(&self, scale: DVec3) -> SmokeDomain {
        SmokeDomain {
            size: self.size * scale.abs(),
            ..self.clone()
        }
    }
    /// The world box simulated for a domain item with `world` as its
    /// world matrix: Size times the item's scale, from its place up.
    pub fn world_box(&self, world: glam::DMat4) -> (DVec3, DVec3) {
        let (scale, _, position) = world.to_scale_rotation_translation();
        self.scaled(scale.abs()).box_at(position)
    }
    /// The box in the item's own space.
    pub fn local_box(&self) -> (DVec3, DVec3) {
        self.box_at(DVec3::ZERO)
    }
    /// Voxels along each side.
    pub fn dims(&self) -> [u64; 3] {
        let n = |s: f64| (s / self.voxel_size).ceil().max(1.0) as u64;
        [n(self.size.x), n(self.size.y), n(self.size.z)]
    }
}

/// The finest and coarsest Voxel Size, m: a tenth of a millimetre is fine
/// enough for a match flame in close-up (physics plan section 12).
pub const MIN_VOXEL_SIZE: f64 = 1.0e-4;
pub const MAX_VOXEL_SIZE: f64 = 10.0;

/// The most voxels a domain may have: 2048³ (physics plan section 12).
/// The solver's boxes follow the smoke (the CFL Number is never 0 here),
/// so only the voxels round the smoke cost memory and time, at most 256³
/// of them together (`operandi_physics::MAX_VOXELS`).
pub const MAX_VOXELS: u64 = 1 << 33;
#[cfg(feature = "physics")]
const _: () = assert!(
    MAX_VOXELS == operandi_physics::MAX_DOMAIN_VOXELS
        && crate::physics_estimate::MAX_BUSY_VOXELS == operandi_physics::MAX_VOXELS
);

/// What a smoke source looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    /// Smoke and heat.
    #[default]
    Smoke,
    /// Fuel and heat: it burns.
    Fire,
}

impl SourceKind {
    pub fn word(self) -> &'static str {
        match self {
            SourceKind::Smoke => "smoke",
            SourceKind::Fire => "fire",
        }
    }
    pub fn from_word(w: &str) -> Option<Self> {
        match w.trim().to_ascii_lowercase().as_str() {
            "smoke" => Some(SourceKind::Smoke),
            "fire" => Some(SourceKind::Fire),
            _ => None,
        }
    }
}

/// A smoke source's settings (`PhysicsData::SmokeSource` on a mesh item
/// or a locator). A mesh emits from a shell around its surface
/// (Thickness); anything else from a ball (Radius) at its position.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SmokeSource {
    /// The domain it puts smoke into; `None`: every domain of its solver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<u64>,
    pub enabled: bool,
    /// Density added per second.
    pub density: f64,
    /// Kelvin above ambient that the air it covers is heated to.
    pub temperature: f64,
    /// Fuel added per second; above 0 it burns.
    pub fuel: f64,
    /// m/s the source blows the air at, in the item's own space.
    pub velocity: DVec3,
    /// m: a locator's ball.
    pub radius: f64,
    /// m: how thick a mesh's shell is.
    pub thickness: f64,
    /// Frames it emits during; `None` from the start or to the end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<i32>,
    /// The simulated item it emits from (native version 161): a Particles
    /// item or a Material Body (a ball of Radius around each point), a
    /// cloth (a shell of Thickness around it) or a rigid body (it rides
    /// the body). `None`: its own ball or mesh where it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emit_from: Option<u64>,
    /// How much of the motion of what it emits from the air takes, 0 to 1
    /// (native version 161).
    #[serde(skip_serializing_if = "is_zero")]
    pub inherit: f64,
    /// With Emit From: a simulation value of what it emits from that
    /// says how much each particle or point emits, 0 to 1 (native version
    /// 164). `None`: all alike.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_value: Option<String>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for SmokeSource {
    fn default() -> Self {
        Self::of(SourceKind::Smoke)
    }
}

impl SmokeSource {
    pub fn of(kind: SourceKind) -> Self {
        let fire = kind == SourceKind::Fire;
        Self {
            domain: None,
            enabled: true,
            density: if fire { 0.0 } else { 1.0 },
            temperature: 300.0,
            fuel: if fire { 1.0 } else { 0.0 },
            velocity: DVec3::ZERO,
            radius: 0.25,
            thickness: 0.1,
            start: None,
            end: None,
            emit_from: None,
            inherit: 0.0,
            by_value: None,
        }
    }
}

/// One change to a Smoke Domain.
#[derive(Clone, Debug, PartialEq)]
pub enum DomainEdit {
    Solver(Option<u64>),
    Enabled(bool),
    VoxelSize(f64),
    Size(DVec3),
    Buoyancy(f64),
    Weight(f64),
    Fade(f64),
    Cooling(f64),
    Swirl(f64),
    Collide(bool),
    ClosedFloor(bool),
    Grow(bool),
    Ignition(f64),
    BurnRate(f64),
    FlameHeat(f64),
    FlameSmoke(f64),
    Expansion(f64),
    BurnMode(BurnMode),
    RichLimit(f64),
    FlameLife(f64),
    FlameSpeed(f64),
    Substeps(u32),
    Cfl(f64),
    MaxSubsteps(u32),
}

fn between(name: &str, v: f64, lo: f64, hi: f64) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be between {lo} and {hi}"))
    }
}

impl DomainEdit {
    pub fn label(&self) -> &'static str {
        match self {
            DomainEdit::Solver(_) => "Smoke Solver",
            DomainEdit::Enabled(_) => "Smoke Enabled",
            DomainEdit::VoxelSize(_) => "Voxel Size",
            DomainEdit::Size(_) => "Domain Size",
            DomainEdit::Buoyancy(_) => "Buoyancy",
            DomainEdit::Weight(_) => "Smoke Weight",
            DomainEdit::Fade(_) => "Fade",
            DomainEdit::Cooling(_) => "Cooling",
            DomainEdit::Swirl(_) => "Swirl",
            DomainEdit::Collide(_) => "Smoke Collisions",
            DomainEdit::ClosedFloor(_) => "Closed Floor",
            DomainEdit::Grow(_) => "Grow Domain",
            DomainEdit::Ignition(_) => "Ignition",
            DomainEdit::BurnRate(_) => "Burn Rate",
            DomainEdit::FlameHeat(_) => "Flame Heat",
            DomainEdit::FlameSmoke(_) => "Flame Smoke",
            DomainEdit::Expansion(_) => "Expansion",
            DomainEdit::BurnMode(_) => "Burn Mode",
            DomainEdit::RichLimit(_) => "Rich Limit",
            DomainEdit::FlameLife(_) => "Flame Life",
            DomainEdit::FlameSpeed(_) => "Flame Speed",
            DomainEdit::Substeps(_) => "Smoke Substeps",
            DomainEdit::Cfl(_) => "Smoke CFL Number",
            DomainEdit::MaxSubsteps(_) => "Smoke Max Substeps",
        }
    }

    /// Refuses a value out of range. `current` is the domain it would
    /// change, for the voxel budget.
    pub fn check(&self, current: &SmokeDomain) -> Result<()> {
        match self {
            DomainEdit::VoxelSize(v) => between("Voxel Size", *v, MIN_VOXEL_SIZE, MAX_VOXEL_SIZE)?,
            DomainEdit::Size(v) => {
                for s in v.to_array() {
                    between("Size", s, 0.01, 1.0e4)?;
                }
            }
            DomainEdit::Buoyancy(v) => between("Buoyancy", *v, -10.0, 10.0)?,
            DomainEdit::Weight(v) => between("Weight", *v, -100.0, 100.0)?,
            DomainEdit::Fade(v) => between("Fade", *v, 0.0, 100.0)?,
            DomainEdit::Cooling(v) => between("Cooling", *v, 0.0, 100.0)?,
            DomainEdit::Swirl(v) => between("Swirl", *v, 0.0, 100.0)?,
            DomainEdit::Ignition(v) => between("Ignition", *v, 0.0, 1.0e5)?,
            DomainEdit::BurnRate(v) => between("Burn Rate", *v, 0.0, 1.0e3)?,
            DomainEdit::FlameHeat(v) => between("Flame Heat", *v, 0.0, 1.0e5)?,
            DomainEdit::FlameSmoke(v) => between("Flame Smoke", *v, 0.0, 1.0e3)?,
            DomainEdit::Expansion(v) => between("Expansion", *v, 0.0, MAX_EXPANSION)?,
            DomainEdit::RichLimit(v) => between("Rich Limit", *v, 0.0, MAX_RICH_LIMIT)?,
            DomainEdit::FlameLife(v) => between("Flame Life", *v, 0.0, MAX_FLAME_LIFE)?,
            DomainEdit::FlameSpeed(v) => between("Flame Speed", *v, 0.0, MAX_FLAME_SPEED)?,
            DomainEdit::Substeps(v) if !(1..=MAX_SUBSTEPS).contains(v) => {
                return Err("Substeps must be between 1 and 64".into());
            }
            DomainEdit::Cfl(v) => between("CFL Number", *v, MIN_CFL, MAX_CFL)?,
            DomainEdit::MaxSubsteps(v) if !(1..=MAX_SUBSTEPS).contains(v) => {
                return Err("Max Substeps must be between 1 and 64".into());
            }
            _ => {}
        }
        let mut next = current.clone();
        self.apply(&mut next);
        let [x, y, z] = next.dims();
        if x.saturating_mul(y).saturating_mul(z) > MAX_VOXELS {
            return Err(format!(
                "That is {x} × {y} × {z} voxels; a domain may have at most 2048³. Use a larger Voxel Size or a smaller box"
            ));
        }
        Ok(())
    }

    pub fn apply(&self, d: &mut SmokeDomain) {
        match self {
            DomainEdit::Solver(v) => d.solver = *v,
            DomainEdit::Enabled(v) => d.enabled = *v,
            DomainEdit::VoxelSize(v) => d.voxel_size = *v,
            DomainEdit::Size(v) => d.size = *v,
            DomainEdit::Buoyancy(v) => d.buoyancy = *v,
            DomainEdit::Weight(v) => d.weight = *v,
            DomainEdit::Fade(v) => d.fade = *v,
            DomainEdit::Cooling(v) => d.cooling = *v,
            DomainEdit::Swirl(v) => d.swirl = *v,
            DomainEdit::Collide(v) => d.collide = *v,
            DomainEdit::ClosedFloor(v) => d.closed_floor = *v,
            DomainEdit::Grow(v) => d.grow = *v,
            DomainEdit::Ignition(v) => d.ignition = *v,
            DomainEdit::BurnRate(v) => d.burn_rate = *v,
            DomainEdit::FlameHeat(v) => d.flame_heat = *v,
            DomainEdit::FlameSmoke(v) => d.flame_smoke = *v,
            DomainEdit::Expansion(v) => d.expansion = *v,
            DomainEdit::BurnMode(v) => d.burn_mode = *v,
            DomainEdit::RichLimit(v) => d.rich_limit = *v,
            DomainEdit::FlameLife(v) => d.flame_life = *v,
            DomainEdit::FlameSpeed(v) => d.flame_speed = *v,
            // The fewest steps are never more than the most.
            DomainEdit::Substeps(v) => {
                d.substeps = *v;
                d.max_substeps = d.max_substeps.max(*v);
            }
            DomainEdit::Cfl(v) => d.cfl = *v,
            DomainEdit::MaxSubsteps(v) => {
                d.max_substeps = *v;
                d.substeps = d.substeps.min(*v);
            }
        }
    }
}

/// One change to a smoke source.
#[derive(Clone, Debug, PartialEq)]
pub enum SourceEdit {
    Domain(Option<u64>),
    Enabled(bool),
    Density(f64),
    Temperature(f64),
    Fuel(f64),
    Velocity(DVec3),
    Radius(f64),
    Thickness(f64),
    Start(Option<i32>),
    End(Option<i32>),
    EmitFrom(Option<u64>),
    Inherit(f64),
    ByValue(Option<String>),
}

impl SourceEdit {
    pub fn label(&self) -> &'static str {
        match self {
            SourceEdit::Domain(_) => "Source Domain",
            SourceEdit::Enabled(_) => "Source Enabled",
            SourceEdit::Density(_) => "Source Density",
            SourceEdit::Temperature(_) => "Source Temperature",
            SourceEdit::Fuel(_) => "Source Fuel",
            SourceEdit::Velocity(_) => "Source Velocity",
            SourceEdit::Radius(_) => "Source Radius",
            SourceEdit::Thickness(_) => "Source Thickness",
            SourceEdit::Start(_) => "Source Start",
            SourceEdit::End(_) => "Source End",
            SourceEdit::EmitFrom(_) => "Emit From",
            SourceEdit::Inherit(_) => "Inherit Motion",
            SourceEdit::ByValue(_) => "Emit by Value",
        }
    }
    pub fn check(&self) -> Result<()> {
        match self {
            SourceEdit::Density(v) => between("Density", *v, 0.0, 1.0e4),
            SourceEdit::Temperature(v) => between("Temperature", *v, 0.0, 1.0e5),
            SourceEdit::Fuel(v) => between("Fuel", *v, 0.0, 1.0e4),
            SourceEdit::Velocity(v) if !v.is_finite() => Err("Velocity must be finite".into()),
            SourceEdit::Radius(v) => between("Radius", *v, 0.001, 1.0e3),
            SourceEdit::Thickness(v) => between("Thickness", *v, 0.001, 1.0e3),
            SourceEdit::Inherit(v) => between("Inherit Motion", *v, 0.0, 1.0),
            SourceEdit::ByValue(Some(name)) => crate::physics_values::check(name, None),
            _ => Ok(()),
        }
    }
    pub fn apply(&self, s: &mut SmokeSource) {
        match self {
            SourceEdit::Domain(v) => s.domain = *v,
            SourceEdit::Enabled(v) => s.enabled = *v,
            SourceEdit::Density(v) => s.density = *v,
            SourceEdit::Temperature(v) => s.temperature = *v,
            SourceEdit::Fuel(v) => s.fuel = *v,
            SourceEdit::Velocity(v) => s.velocity = *v,
            SourceEdit::Radius(v) => s.radius = *v,
            SourceEdit::Thickness(v) => s.thickness = *v,
            SourceEdit::Start(v) => s.start = *v,
            SourceEdit::End(v) => s.end = *v,
            SourceEdit::EmitFrom(v) => s.emit_from = *v,
            SourceEdit::Inherit(v) => s.inherit = *v,
            SourceEdit::ByValue(v) => s.by_value = v.clone(),
        }
    }
}

impl Item {
    /// Whether a smoke source can emit from it: a Particles item, a
    /// Material Body, a cloth, a Whitewater or a rigid body (not an
    /// Instancer's).
    pub fn can_emit_smoke(&self) -> bool {
        self.particles().is_some()
            || self.continuum().is_some()
            || self.cloth().is_some()
            || self.whitewater().is_some()
            || self.physics_body().is_some() && self.replicator.is_none()
    }

    /// Its Smoke Domain settings (a VDB Volume item).
    pub fn smoke_domain(&self) -> Option<&SmokeDomain> {
        self.volume.as_ref()?;
        match self.common.physics.as_deref() {
            Some(PhysicsData::SmokeDomain(d)) => Some(d),
            _ => None,
        }
    }
    pub fn smoke_domain_mut(&mut self) -> Option<&mut SmokeDomain> {
        self.volume.as_ref()?;
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::SmokeDomain(d)) => Some(d),
            _ => None,
        }
    }
    pub fn smoke_source(&self) -> Option<&SmokeSource> {
        match self.common.physics.as_deref() {
            Some(PhysicsData::SmokeSource(s)) => Some(s),
            _ => None,
        }
    }
    pub fn smoke_source_mut(&mut self) -> Option<&mut SmokeSource> {
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::SmokeSource(s)) => Some(s),
            _ => None,
        }
    }
    /// Whether it can be a smoke source: a mesh with polygons, or a
    /// locator that isn't a physics item of its own.
    pub fn can_be_smoke_source(&self) -> bool {
        self.common.physics.is_none()
            && ((self.is_mesh() && self.replicator.is_none() && !self.is_particles())
                || self.locator == Some(crate::locator::LocatorKind::Plain))
    }
}

impl Scene {
    pub fn smoke_domains(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.smoke_domain().is_some())
    }
    pub fn smoke_sources(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.smoke_source().is_some())
    }
    /// The solver a domain belongs to: its own pick when that is still a
    /// solver, else the scene's first one.
    pub fn solver_of_smoke(&self, item: &Item) -> Option<u64> {
        let d = item.smoke_domain()?;
        if let Some(id) = d.solver
            && self.item(id).is_some_and(|s| s.dynamics_solver().is_some())
        {
            return Some(id);
        }
        self.dynamics_solvers().next().map(|s| s.id)
    }

    /// Adds a Smoke Domain at `position`: a VDB Volume item with the
    /// domain settings. The selection is left alone.
    pub fn add_smoke_domain(&mut self, position: DVec3) -> Result<u64> {
        self.add_smoke_domain_of(SmokeDomain::default(), position)
    }

    /// [`Self::add_smoke_domain`] with the settings `domain`.
    pub fn add_smoke_domain_of(&mut self, domain: SmokeDomain, position: DVec3) -> Result<u64> {
        let id = self.add_volume(crate::volume::Volume::default())?;
        let name = self.free_name(DOMAIN_NAME);
        let (lo, hi) = domain.local_box();
        let item = self.item_mut(id).expect("just added");
        item.name = name;
        item.transform.translation = position;
        if let Some(v) = item.volume.as_deref_mut() {
            v.bounds = Some([lo, hi]);
            v.emission = 1.0;
        }
        item.common.physics = Some(Box::new(PhysicsData::SmokeDomain(domain)));
        Ok(id)
    }
}

/// Whether `scene` has a fire whose flame lasts (Flame Life, PHYS-Q62),
/// which an older build would show only where fuel burns
/// (`scene-features/flame_life.feature`).
pub(crate) fn has_lasting_flame(scene: &Scene) -> bool {
    // Without fuel nothing burns, so there is no flame to last.
    let fuel = (scene.smoke_sources()).any(|i| i.smoke_source().is_some_and(|s| s.fuel != 0.0));
    fuel && (scene.smoke_domains()).any(|i| i.smoke_domain().is_some_and(|d| d.flame_life != 0.0))
}

/// Whether `scene` has a fire whose flame moves on through fuel beside it
/// (Flame Speed, PHYS-Q66), which an older build would leave to catch only
/// from the hot air (`scene-features/flame_speed.feature`).
pub(crate) fn has_flame_speed(scene: &Scene) -> bool {
    // Without fuel nothing burns, so there is no flame to move on.
    let fuel = (scene.smoke_sources()).any(|i| i.smoke_source().is_some_and(|s| s.fuel != 0.0));
    fuel && (scene.smoke_domains()).any(|i| i.smoke_domain().is_some_and(|d| d.flame_speed != 0.0))
}

/// The written `.vdb` file of each domain at the current time
/// (`Scene::smoke_files`). Shared by scene copies, never saved, and equal
/// to any other: like `PhysicsPoses`, a view of the cache.
#[derive(Clone, Default)]
pub struct SmokeFiles(Arc<BTreeMap<u64, PathBuf>>);

impl SmokeFiles {
    pub fn new(files: BTreeMap<u64, PathBuf>) -> Self {
        Self(Arc::new(files))
    }
    /// Cache identity, as `PhysicsPoses::same_snapshot`.
    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || (self.is_empty() && other.is_empty())
    }
    pub fn get(&self, id: u64) -> Option<&PathBuf> {
        self.0.get(&id)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u64, &PathBuf)> + '_ {
        self.0.iter().map(|(&id, p)| (id, p))
    }
}

impl PartialEq for SmokeFiles {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for SmokeFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SmokeFiles({})", self.0.len())
    }
}

/// The scene with every simulated domain's volume reading its current
/// frame's file; `None` when nothing is simulated (`meshops/evaluate.rs`).
/// A domain's volume as it shows simulated frame `file`: read from that
/// file, as it was written.
pub fn shown_volume(volume: &crate::volume::Volume, file: &Path) -> crate::volume::Volume {
    let mut v = volume.clone();
    v.file = file.to_string_lossy().into_owned();
    v.sequence = false;
    // Warm smoke also has temperature. Only burning fuel emits by
    // default, unless the artist picks a different grid.
    if v.temperature_grid.is_empty() {
        v.temperature_grid = "flame".into();
    }
    v.center = false;
    v.unit_scale = 1.0;
    v.axis_order = crate::volume::AxisOrder::Xyz;
    v
}

pub fn with_smoke(scene: &Scene) -> Option<Scene> {
    if scene.smoke_files.is_empty() {
        return None;
    }
    let mut out = scene.clone();
    let mut changed = false;
    for (id, file) in scene.smoke_files.iter() {
        let Some(item) = out.item_mut(id) else {
            continue;
        };
        let Some(domain) = item.smoke_domain().cloned() else {
            continue;
        };
        // The smoke was simulated in an unturned box of Size times the
        // item's scale, written in unscaled metres: it is shown without
        // the item's turn and scale, so scaling grows the box instead of
        // stretching the smoke. (Under a parent the parent's still apply.)
        let mut domain = domain;
        if item.parent.is_none() {
            let scale = item.transform.scale;
            domain = domain.scaled(scale);
            item.transform.scale = DVec3::ONE;
            item.transform.rotation = DVec3::ZERO;
            item.transform.shear = Default::default();
        }
        if let Some(v) = item.volume.as_deref_mut() {
            *v = shown_volume(v, file);
            let (lo, hi) = domain.local_box();
            v.bounds = Some([lo, hi]);
            changed = true;
        }
    }
    changed.then_some(out)
}
